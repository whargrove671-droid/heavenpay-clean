// Copyright (c) 2026 HavenPay Technologies Limited

//! Identity HTTP routes — WebAuthn registration and authentication.
//!
//! ## Endpoints
//!
//! | Method | Path                              | Description                            |
//! |--------|-----------------------------------|----------------------------------------|
//! | POST   | `/v1/auth/register/begin`         | Start passkey registration ceremony    |
//! | POST   | `/v1/auth/register/finish`        | Complete passkey registration          |
//! | POST   | `/v1/auth/authenticate/begin`     | Start passkey authentication ceremony  |
//! | POST   | `/v1/auth/authenticate/finish`    | Complete passkey authentication        |
//! | DELETE | `/v1/auth/session`                | Revoke the current session (logout)    |
//! | GET    | `/v1/users/me`                    | Get own user profile                   |
//!
//! ## WebAuthn Ceremony Flow
//!
//! ```text
//! Client                           Server
//!   |  POST /register/begin         |
//!   | --------------------------->  |  Creates pending user + device
//!   |  { user_id, options_json }    |  Returns challenge options
//!   | <---------------------------  |  Server persists challenge state
//!   |                               |
//!   |  [user interacts with authn.] |
//!   |                               |
//!   |  POST /register/finish        |
//!   | --------------------------->  |  Verifies attestation
//!   |  { user_id, response_json }   |  Activates user + device
//!   |  { bearer_token, session_id } |  Returns session
//!   | <---------------------------  |
//! ```

use axum::{
    extract::{Extension, State},
    http::StatusCode,
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};

use crate::{
    app_state::AppState,
    errors::ApiError,
    middleware::auth::{auth_middleware, CurrentUser},
};
use havenpay_identity::domain::device::DeviceId;
use havenpay_identity::domain::user::UserId;

/// Build the identity router.
pub fn router() -> Router<AppState> {
    let public_routes = Router::new()
        // Registration ceremony
        .route("/v1/auth/register/begin", post(register_begin))
        .route("/v1/auth/register/finish", post(register_finish))
        // Authentication ceremony
        .route("/v1/auth/authenticate/begin", post(authenticate_begin))
        .route("/v1/auth/authenticate/finish", post(authenticate_finish))
        .route_layer(axum::middleware::from_fn(
            crate::middleware::idempotency::idempotency_middleware,
        ));

    let protected_routes = Router::new()
        // Session management
        .route("/v1/auth/session", delete(revoke_session))
        // User profile and device management
        .route("/v1/users/me", get(get_me))
        .route("/v1/users/me/devices", get(list_my_devices))
        .route("/v1/users/me/devices/:id", delete(revoke_my_device))
        .route("/v1/sessions", get(list_sessions))
        .route_layer(axum::middleware::from_fn(auth_middleware));

    public_routes.merge(protected_routes)
}

// ============================================================================
// Request / Response types
// ============================================================================

#[derive(Debug, Deserialize)]
struct RegisterBeginRequest {
    /// Optional pseudonymous display name.
    display_name: Option<String>,
    /// Human-readable device label (e.g. "iPhone 15").
    device_name: String,
}

#[derive(Debug, Serialize)]
struct RegisterBeginResponse {
    user_id: String,
    device_id: String,
    /// WebAuthn `PublicKeyCredentialCreationOptions` — forward to the authenticator.
    options: serde_json::Value,
    /// Server-side challenge state. The client must echo this back in the finish step.
    /// In production this would be stored in a short-lived server-side session or cookie,
    /// not returned to the client. This is returned for simplicity during development.
    #[serde(skip_serializing_if = "Option::is_none")]
    _dev_state: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RegisterFinishRequest {
    user_id: String,
    device_id: String,
    /// Server-side challenge state from the begin step.
    state: String,
    /// JSON response from the authenticator (`navigator.credentials.create()` result).
    response: serde_json::Value,
}

#[derive(Debug, Serialize)]
struct RegisterFinishResponse {
    session_id: String,
    /// Opaque bearer token. Include as `Authorization: Bearer <token>` header.
    bearer_token: String,
    expires_at: String,
}

#[derive(Debug, Deserialize)]
struct AuthenticateBeginRequest {
    user_id: String,
}

#[derive(Debug, Serialize)]
struct AuthenticateBeginResponse {
    /// WebAuthn `PublicKeyCredentialRequestOptions` — forward to the authenticator.
    options: serde_json::Value,
    /// Development-only: server-side challenge state.
    #[serde(skip_serializing_if = "Option::is_none")]
    _dev_state: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AuthenticateFinishRequest {
    user_id: String,
    device_id: String,
    /// Server-side challenge state from the begin step.
    state: String,
    /// JSON response from the authenticator (`navigator.credentials.get()` result).
    response: serde_json::Value,
}

#[derive(Debug, Serialize)]
struct AuthenticateFinishResponse {
    session_id: String,
    bearer_token: String,
    expires_at: String,
}

#[derive(Debug, Serialize)]
struct UserProfileResponse {
    id: String,
    display_name: Option<String>,
    status: String,
    roles: Vec<String>,
}

// ============================================================================
// Handlers
// ============================================================================

/// `POST /v1/auth/register/begin`
async fn register_begin(
    State(state): State<AppState>,
    Json(body): Json<RegisterBeginRequest>,
) -> Result<(StatusCode, Json<RegisterBeginResponse>), ApiError> {
    let result = state
        .identity()
        .begin_registration(body.display_name, body.device_name)
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "register begin failed");
            ApiError::internal(e)
        })?;

    let options: serde_json::Value = serde_json::from_str(&result.options_json)
        .map_err(|e| ApiError::internal(anyhow::anyhow!(e)))?;

    Ok((
        StatusCode::OK,
        Json(RegisterBeginResponse {
            user_id: result.user_id.to_string(),
            device_id: result.device_id.to_string(),
            options,
            _dev_state: None,
        }),
    ))
}

/// `POST /v1/auth/register/finish`
async fn register_finish(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(body): Json<RegisterFinishRequest>,
) -> Result<(StatusCode, Json<RegisterFinishResponse>), ApiError> {
    let user_id = parse_uuid_user_id(&body.user_id)?;
    let device_id = parse_uuid_device_id(&body.device_id)?;
    let response_json = serde_json::to_string(&body.response)
        .map_err(|e| ApiError::invalid_request(format!("invalid response: {e}")))?;

    let ip = headers
        .get("x-forwarded-for")
        .or_else(|| headers.get("x-real-ip"))
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let ua = headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    let result = state
        .identity()
        .finish_registration(user_id, device_id, &body.state, &response_json, ip, ua)
        .await
        .map_err(|e| {
            tracing::warn!(error = %e, "register finish failed");
            ApiError::client(havenpay_common::ErrorCode::InvalidRequest, e.to_string())
        })?;

    Ok((
        StatusCode::CREATED,
        Json(RegisterFinishResponse {
            session_id: result.session_id.to_string(),
            bearer_token: result.bearer_token,
            expires_at: result.expires_at.to_rfc3339(),
        }),
    ))
}

/// `POST /v1/auth/authenticate/begin`
async fn authenticate_begin(
    State(state): State<AppState>,
    Json(body): Json<AuthenticateBeginRequest>,
) -> Result<Json<AuthenticateBeginResponse>, ApiError> {
    let user_id = parse_uuid_user_id(&body.user_id)?;

    let passkeys = if let Some(creds_repo) = state.identity().credentials() {
        let stored = creds_repo
            .find_by_user_id(user_id)
            .await
            .unwrap_or_default();
        stored
            .into_iter()
            .filter_map(|c| {
                serde_json::from_str::<webauthn_rs::prelude::Passkey>(&c.passkey_json).ok()
            })
            .collect()
    } else {
        vec![]
    };

    let result = state
        .identity()
        .begin_authentication(user_id, passkeys)
        .await
        .map_err(|e| {
            tracing::warn!(error = %e, "authentication begin failed");
            ApiError::internal(e)
        })?;

    let options: serde_json::Value = serde_json::from_str(&result.options_json)
        .map_err(|e| ApiError::internal(anyhow::anyhow!(e)))?;

    Ok(Json(AuthenticateBeginResponse {
        options,
        _dev_state: None,
    }))
}

/// `POST /v1/auth/authenticate/finish`
async fn authenticate_finish(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(body): Json<AuthenticateFinishRequest>,
) -> Result<Json<AuthenticateFinishResponse>, ApiError> {
    let user_id = parse_uuid_user_id(&body.user_id)?;
    let device_id = parse_uuid_device_id(&body.device_id)?;
    let response_json = serde_json::to_string(&body.response)
        .map_err(|e| ApiError::invalid_request(format!("invalid response: {e}")))?;

    let ip = headers
        .get("x-forwarded-for")
        .or_else(|| headers.get("x-real-ip"))
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let ua = headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    let creds_repo = state
        .identity()
        .credentials()
        .ok_or_else(|| ApiError::internal(anyhow::anyhow!("credential repository unavailable")))?;

    let stored_creds = creds_repo
        .find_by_user_id(user_id)
        .await
        .map_err(|e| ApiError::internal(anyhow::anyhow!(e)))?;

    let target_cred_id = body.response.get("id").and_then(|v| v.as_str());
    let target_raw_id = body.response.get("rawId").and_then(|v| v.as_str());

    let stored_passkey = stored_creds
        .iter()
        .find_map(|c| {
            let passkey =
                serde_json::from_str::<webauthn_rs::prelude::Passkey>(&c.passkey_json).ok()?;
            let passkey_hex = hex::encode(passkey.cred_id().as_ref());
            let passkey_b64 = base64::Engine::encode(
                &base64::engine::general_purpose::URL_SAFE_NO_PAD,
                passkey.cred_id().as_ref(),
            );
            let matches = if let Some(id) = target_cred_id {
                c.credential_id == id || passkey_hex == id || passkey_b64 == id
            } else if let Some(raw_id) = target_raw_id {
                c.credential_id == raw_id || passkey_hex == raw_id || passkey_b64 == raw_id
            } else {
                false
            };
            if matches {
                Some(passkey)
            } else {
                None
            }
        })
        .or_else(|| {
            // Fallback to first valid passkey if ID matching did not match
            stored_creds.into_iter().find_map(|c| {
                serde_json::from_str::<webauthn_rs::prelude::Passkey>(&c.passkey_json).ok()
            })
        })
        .ok_or_else(|| {
            ApiError::invalid_request("no matching passkey credential found for user")
        })?;

    let result = state
        .identity()
        .finish_authentication(
            user_id,
            device_id,
            &body.state,
            &response_json,
            stored_passkey,
            ip,
            ua,
        )
        .await
        .map_err(|e| {
            tracing::warn!(error = %e, "authentication finish failed");
            ApiError::client(havenpay_common::ErrorCode::InvalidRequest, e.to_string())
        })?;

    Ok(Json(AuthenticateFinishResponse {
        session_id: result.session_id.to_string(),
        bearer_token: result.bearer_token,
        expires_at: result.expires_at.to_rfc3339(),
    }))
}

/// `DELETE /v1/auth/session` — revoke the current session (logout).
/// `DELETE /v1/auth/session` — revoke the current session (logout).
async fn revoke_session(
    State(state): State<AppState>,
    Extension(current_user): Extension<CurrentUser>,
) -> Result<StatusCode, ApiError> {
    state
        .identity()
        .revoke_session(current_user.session_id)
        .await
        .map_err(ApiError::internal)?;

    Ok(StatusCode::NO_CONTENT)
}

/// `GET /v1/users/me` — get the authenticated user's profile.
async fn get_me(
    State(state): State<AppState>,
    Extension(current_user): Extension<CurrentUser>,
) -> Result<Json<UserProfileResponse>, ApiError> {
    let user = state
        .identity()
        .get_user(current_user.user_id)
        .await
        .map_err(ApiError::internal)?;

    Ok(Json(UserProfileResponse {
        id: user.id.to_string(),
        display_name: user.display_name,
        status: user.status.to_string(),
        roles: user.roles.iter().map(|r| r.to_string()).collect(),
    }))
}

#[derive(Debug, Serialize)]
struct DeviceResponse {
    id: String,
    name: String,
    status: String,
    aaguid: Option<String>,
    attestation_fmt: String,
    last_used_at: Option<String>,
    created_at: String,
}

/// `GET /v1/users/me/devices` — list all devices registered to the current user.
async fn list_my_devices(
    State(state): State<AppState>,
    Extension(current_user): Extension<CurrentUser>,
) -> Result<Json<Vec<DeviceResponse>>, ApiError> {
    let devices = state
        .identity()
        .list_devices(current_user.user_id)
        .await
        .map_err(ApiError::internal)?;

    let resp = devices
        .into_iter()
        .map(|d| DeviceResponse {
            id: d.id.to_string(),
            name: d.name,
            status: d.status.as_str().to_string(),
            aaguid: d.aaguid,
            attestation_fmt: d.attestation_fmt,
            last_used_at: d.last_used_at.map(|t| t.to_rfc3339()),
            created_at: d.created_at.to_rfc3339(),
        })
        .collect();

    Ok(Json(resp))
}

/// `DELETE /v1/users/me/devices/:id` — revoke a device registered to the current user.
async fn revoke_my_device(
    State(state): State<AppState>,
    Extension(current_user): Extension<CurrentUser>,
    axum::extract::Path(device_id_str): axum::extract::Path<String>,
) -> Result<StatusCode, ApiError> {
    let device_id = parse_uuid_device_id(&device_id_str)?;

    state
        .identity()
        .revoke_device(current_user.user_id, device_id)
        .await
        .map_err(ApiError::internal)?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize)]
struct SessionResponse {
    session_id: String,
    user_id: String,
    roles: Vec<String>,
}

/// `GET /v1/sessions` — list current session information.
async fn list_sessions(
    Extension(current_user): Extension<CurrentUser>,
) -> Result<Json<SessionResponse>, ApiError> {
    Ok(Json(SessionResponse {
        session_id: current_user.session_id.to_string(),
        user_id: current_user.user_id.to_string(),
        roles: current_user.roles.iter().map(|r| r.to_string()).collect(),
    }))
}

// ============================================================================
// Helpers
// ============================================================================

fn parse_uuid_user_id(s: &str) -> Result<UserId, ApiError> {
    s.parse::<uuid::Uuid>()
        .map(UserId)
        .map_err(|_| ApiError::invalid_request(format!("invalid user_id: {s}")))
}

fn parse_uuid_device_id(s: &str) -> Result<DeviceId, ApiError> {
    s.parse::<uuid::Uuid>()
        .map(DeviceId)
        .map_err(|_| ApiError::invalid_request(format!("invalid device_id: {s}")))
}
