// Copyright (c) 2026 HavenPay Technologies Limited

//! Session authentication middleware.
//!
//! Extracts a bearer token from the `Authorization` header, validates it
//! against the database, and injects a `CurrentUser` extension into the
//! request for downstream handlers.
//!
//! ## Usage
//!
//! Apply this middleware only to routes that require authentication. Routes
//! that operate without a session (e.g. registration/authentication begin)
//! must NOT be behind this middleware.
//!
//! ```rust,ignore
//! let protected = Router::new()
//!     .route("/v1/users/me", get(get_me))
//!     .layer(from_fn_with_state(state, auth_middleware));
//! ```

use axum::{
    body::Body,
    extract::Extension,
    http::{Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use serde::Serialize;

use crate::app_state::AppState;
use havenpay_common::ErrorCode;
use havenpay_identity::domain::{session::SessionId, user::UserId};

/// The authenticated principal, injected into request extensions.
#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub user_id: UserId,
    pub session_id: SessionId,
    pub roles: Vec<havenpay_identity::domain::role::Role>,
}

/// Axum middleware function for bearer-token session authentication.
///
/// Returns `401 Unauthorized` if:
/// - The `Authorization` header is missing or not a Bearer token.
/// - The token does not match any session in the database.
/// - The session is expired or revoked.
/// - The user account is not active.
pub async fn auth_middleware(
    Extension(state): Extension<AppState>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    let token = match extract_bearer_token(&request) {
        Some(t) => t,
        None => return unauthorized("missing or invalid Authorization header"),
    };

    match state.identity().validate_session(&token).await {
        Ok((session, user)) => {
            let current = CurrentUser {
                user_id: user.id,
                session_id: session.id,
                roles: user.roles.clone(),
            };
            request.extensions_mut().insert(current);
            next.run(request).await
        }
        Err(e) => {
            tracing::debug!(error = %e, "session validation failed");
            unauthorized("invalid or expired session")
        }
    }
}

/// Extract the raw token from `Authorization: Bearer <token>`.
fn extract_bearer_token(request: &Request<Body>) -> Option<String> {
    let header = request
        .headers()
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?;

    header.strip_prefix("Bearer ").map(str::to_string)
}

/// Build a 401 Unauthorized response.
fn unauthorized(message: &str) -> Response {
    #[derive(Serialize)]
    struct Body {
        error: ErrorBody,
    }
    #[derive(Serialize)]
    struct ErrorBody {
        code: ErrorCode,
        message: String,
    }

    (
        StatusCode::UNAUTHORIZED,
        Json(Body {
            error: ErrorBody {
                code: ErrorCode::Unauthorized,
                message: message.to_string(),
            },
        }),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn test_extract_bearer_token() {
        let req = Request::builder()
            .header(
                axum::http::header::AUTHORIZATION,
                HeaderValue::from_static("Bearer secret_token_123"),
            )
            .body(Body::empty())
            .unwrap();

        assert_eq!(
            extract_bearer_token(&req),
            Some("secret_token_123".to_string())
        );

        let req_no_header = Request::builder().body(Body::empty()).unwrap();
        assert_eq!(extract_bearer_token(&req_no_header), None);

        let req_basic = Request::builder()
            .header(
                axum::http::header::AUTHORIZATION,
                HeaderValue::from_static("Basic dXNlcjpwYXNz"),
            )
            .body(Body::empty())
            .unwrap();
        assert_eq!(extract_bearer_token(&req_basic), None);
    }

    #[test]
    fn test_unauthorized_response() {
        let resp = unauthorized("Access denied");
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }
}
