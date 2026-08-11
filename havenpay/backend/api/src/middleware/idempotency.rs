// Copyright (c) 2026 HavenPay Technologies Limited

//! Idempotency Middleware for Axum.
//!
//! Intercepts state-modifying HTTP methods (POST, PUT, PATCH) that carry
//! an `Idempotency-Key` header.  On first execution the response is
//! persisted; subsequent identical requests return the cached response
//! without re-executing the handler.
//!
//! # Behaviour
//!
//! 1. Extract `Idempotency-Key` header (UUID).
//! 2. Compute SHA-256 hash of the request body.
//! 3. Call `IdempotencyRepository::try_acquire`.
//!    - **Cache hit** → return cached status + body immediately.
//!    - **Cache miss** → proceed, capture the response, persist it.
//! 4. Non-mutating methods (GET, DELETE, OPTIONS, HEAD) pass through.

use axum::{
    body::{self, Body},
    extract::Extension,
    http::{header, Method, Request, Response, StatusCode},
    middleware::Next,
};
use sha2::{Digest, Sha256};
use std::sync::Arc;

use crate::app_state::AppState;
use havenpay_common::idempotency::{IdempotencyRecord, IdempotencyRepository};

/// Shared state required by the idempotency middleware.
#[allow(dead_code)]
#[derive(Clone)]
pub struct IdempotencyState {
    pub repo: Arc<dyn IdempotencyRepository>,
}

/// Axum middleware function for idempotent request handling.
pub async fn idempotency_middleware(
    Extension(state): Extension<AppState>,
    request: Request<Body>,
    next: Next,
) -> Response<Body> {
    // Only intercept mutating methods.
    let method = request.method().clone();
    if !matches!(method, Method::POST | Method::PUT | Method::PATCH) {
        return next.run(request).await;
    }

    // Extract the idempotency key header.
    let idem_key = match request
        .headers()
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<uuid::Uuid>().ok())
    {
        Some(key) => key,
        None => {
            // No idempotency key — pass through (or enforce by returning 400).
            return next.run(request).await;
        }
    };

    // Read body for hashing, then reconstruct the request.
    let (parts, req_body) = request.into_parts();
    let user_id = parts
        .extensions
        .get::<crate::middleware::auth::CurrentUser>()
        .map(|u| u.user_id.0);

    let body_bytes = match body::to_bytes(req_body, 1_048_576).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return Response::builder()
                .status(StatusCode::PAYLOAD_TOO_LARGE)
                .body(Body::from("request body too large"))
                .unwrap_or_default();
        }
    };

    let body_hash = hex::encode(Sha256::digest(&body_bytes));
    let request_path = parts.uri.path().to_string();
    let method_str = method.as_str().to_string();
    let request_hash = hex::encode(Sha256::digest(
        format!("{}:{}:{}", method_str, request_path, body_hash).as_bytes(),
    ));

    // Try to acquire the idempotency lock.
    match state
        .idempotency()
        .try_acquire(idem_key, &method_str, &request_path, &request_hash, user_id)
        .await
    {
        Ok(Some(cached)) => {
            // Cache hit — return the stored response.
            tracing::debug!(
                idempotency_key = %idem_key,
                "returning cached idempotent response"
            );
            let status = StatusCode::from_u16(cached.status_code as u16).unwrap_or(StatusCode::OK);
            let body_str = serde_json::to_string(&cached.response_body).unwrap_or_default();
            Response::builder()
                .status(status)
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-idempotent-replayed", "true")
                .body(Body::from(body_str))
                .unwrap_or_default()
        }
        Ok(None) => {
            // First execution — run the handler.
            let reconstructed = Request::from_parts(parts, Body::from(body_bytes));
            let response = next.run(reconstructed).await;

            // Capture and persist the response only if successful (2xx).
            let (resp_parts, resp_body) = response.into_parts();
            let resp_bytes = body::to_bytes(resp_body, 10_485_760)
                .await
                .unwrap_or_default();

            if resp_parts.status.is_success() {
                let resp_body_value: serde_json::Value =
                    serde_json::from_slice(&resp_bytes).unwrap_or(serde_json::Value::Null);

                let record = IdempotencyRecord {
                    key: idem_key,
                    http_method: method_str,
                    request_path,
                    request_hash,
                    user_id,
                    status_code: resp_parts.status.as_u16() as i16,
                    response_headers: serde_json::json!({}),
                    response_body: resp_body_value,
                    created_at: chrono::Utc::now(),
                    expires_at: chrono::Utc::now() + chrono::Duration::hours(24),
                };

                if let Err(err) = state.idempotency().save_response(&record).await {
                    tracing::error!(
                        idempotency_key = %idem_key,
                        error = %err,
                        "failed to persist idempotency response"
                    );
                }
            }

            Response::from_parts(resp_parts, Body::from(resp_bytes))
        }
        Err(err) => {
            tracing::error!(
                idempotency_key = %idem_key,
                error = %err,
                "idempotency lock acquisition failed"
            );
            // On conflict (different body, same key) return 422.
            let status = if matches!(
                err,
                havenpay_common::repository::CommonRepositoryError::Conflict(_)
            ) {
                StatusCode::UNPROCESSABLE_ENTITY
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            };
            Response::builder()
                .status(status)
                .body(Body::from(err.to_string()))
                .unwrap_or_default()
        }
    }
}
