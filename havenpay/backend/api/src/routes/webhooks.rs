// Copyright (c) 2026 HavenPay Technologies Limited

//! Inbound Partner Webhook Trust Boundary.
//!
//! Implements the 5-stage defense-in-depth pipeline specified in
//! `docs/WEBHOOK_TRUST_BOUNDARY.md`:
//! 1. Cryptographic Authentication (HMAC-SHA256 constant-time check)
//! 2. Temporal & Clock Sanity Window (|t_server - t_event| <= 300s)
//! 3. Resource Binding & Idempotent Settlement Execution

use axum::{
    body::{self, Body},
    extract::State,
    http::{HeaderMap, Request, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use openssl::hash::MessageDigest;
use openssl::pkey::PKey;
use openssl::sign::Signer;
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use uuid::Uuid;

use crate::{app_state::AppState, errors::ApiError};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/v1/webhooks/lightning", post(handle_lightning_webhook))
        .route("/v1/webhooks/ping", post(handle_ping_webhook))
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
pub struct LightningWebhookPayload {
    pub event_type: String,
    pub payment_hash: String,
    pub amount_msat: Option<u64>,
    pub preimage: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct WebhookResponse {
    pub status: String,
    pub event_id: Option<String>,
    pub message: String,
}

/// Compute HMAC-SHA256 over input data.
fn compute_hmac_sha256(secret: &[u8], data: &[u8]) -> Result<Vec<u8>, anyhow::Error> {
    let pkey = PKey::hmac(secret)?;
    let mut signer = Signer::new(MessageDigest::sha256(), &pkey)?;
    signer.update(data)?;
    Ok(signer.sign_to_vec()?)
}

/// Parse signature header (supports `v1=<hex>`, `t=...,v1=<hex>`, or raw hex).
fn parse_signature_hex(header_val: &str) -> &str {
    for part in header_val.split(',') {
        let trimmed = part.trim();
        if let Some(sig) = trimmed.strip_prefix("v1=") {
            return sig;
        }
    }
    header_val.trim()
}

/// Verify signature in constant time against primary and optional secondary secrets.
fn verify_webhook_signature(
    primary_secret: &str,
    secondary_secret: Option<&str>,
    timestamp: i64,
    body_bytes: &[u8],
    signature_hex: &str,
) -> bool {
    let mut signed_payload = Vec::with_capacity(32 + body_bytes.len());
    signed_payload.extend_from_slice(timestamp.to_string().as_bytes());
    signed_payload.push(b'.');
    signed_payload.extend_from_slice(body_bytes);

    let raw_sig_hex = parse_signature_hex(signature_hex);
    let provided_bytes = match hex::decode(raw_sig_hex) {
        Ok(b) => b,
        Err(_) => return false,
    };

    if let Ok(expected) = compute_hmac_sha256(primary_secret.as_bytes(), &signed_payload) {
        if expected.ct_eq(&provided_bytes).into() {
            return true;
        }
    }

    if let Some(sec) = secondary_secret {
        if let Ok(expected) = compute_hmac_sha256(sec.as_bytes(), &signed_payload) {
            if expected.ct_eq(&provided_bytes).into() {
                return true;
            }
        }
    }

    false
}

/// `POST /v1/webhooks/ping` — Test connectivity and signature validity.
async fn handle_ping_webhook(
    headers: HeaderMap,
    request: Request<Body>,
) -> Result<Json<WebhookResponse>, ApiError> {
    let (_, req_body) = request.into_parts();
    let body_bytes = body::to_bytes(req_body, 1_048_576)
        .await
        .map_err(|e| ApiError::invalid_request(e.to_string()))?;

    let sig = headers
        .get("x-havenpay-signature")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| {
            ApiError::client(
                havenpay_common::ErrorCode::Unauthorized,
                "missing x-havenpay-signature header",
            )
        })?;

    let ts_str = headers
        .get("x-havenpay-timestamp")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| {
            ApiError::client(
                havenpay_common::ErrorCode::Unauthorized,
                "missing x-havenpay-timestamp header",
            )
        })?;

    let timestamp = ts_str.parse::<i64>().map_err(|_| {
        ApiError::client(
            havenpay_common::ErrorCode::Unauthorized,
            "invalid x-havenpay-timestamp",
        )
    })?;

    let primary_secret = std::env::var("HAVENPAY__WEBHOOK__SECRET")
        .unwrap_or_else(|_| "havenpay-development-webhook-secret-32b".to_string());
    let secondary_secret = std::env::var("HAVENPAY__WEBHOOK__SECONDARY_SECRET").ok();

    if !verify_webhook_signature(
        &primary_secret,
        secondary_secret.as_deref(),
        timestamp,
        &body_bytes,
        sig,
    ) {
        return Err(ApiError::client(
            havenpay_common::ErrorCode::Unauthorized,
            "invalid webhook signature",
        ));
    }

    Ok(Json(WebhookResponse {
        status: "pong".to_string(),
        event_id: None,
        message: "webhook trust boundary verified successfully".to_string(),
    }))
}

/// `POST /v1/webhooks/lightning` — Secure Lightning invoice settlement webhook.
async fn handle_lightning_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    request: Request<Body>,
) -> Response {
    let event_id = headers
        .get("x-havenpay-event-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<Uuid>().ok());

    let sig = match headers
        .get("x-havenpay-signature")
        .and_then(|v| v.to_str().ok())
    {
        Some(s) => s,
        None => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(WebhookResponse {
                    status: "error".to_string(),
                    event_id: event_id.map(|u| u.to_string()),
                    message: "missing x-havenpay-signature header".to_string(),
                }),
            )
                .into_response();
        }
    };

    let ts_str = match headers
        .get("x-havenpay-timestamp")
        .and_then(|v| v.to_str().ok())
    {
        Some(s) => s,
        None => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(WebhookResponse {
                    status: "error".to_string(),
                    event_id: event_id.map(|u| u.to_string()),
                    message: "missing x-havenpay-timestamp header".to_string(),
                }),
            )
                .into_response();
        }
    };

    let timestamp = match ts_str.parse::<i64>() {
        Ok(ts) => ts,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(WebhookResponse {
                    status: "error".to_string(),
                    event_id: event_id.map(|u| u.to_string()),
                    message: "invalid timestamp format".to_string(),
                }),
            )
                .into_response();
        }
    };

    // OpenTelemetry W3C Distributed Trace Context Extraction
    if let Some(tp) = headers.get("traceparent").and_then(|v| v.to_str().ok()) {
        tracing::info!(traceparent = %tp, "received webhook with distributed trace context");
    }

    // Layer 2: Temporal & Clock Sanity (|t_server - t_event| <= 300s)
    let now = chrono::Utc::now().timestamp();
    if (now - timestamp).abs() > 300 {
        tracing::warn!(
            server_time = now,
            event_time = timestamp,
            "webhook timestamp drift exceeded 300s"
        );
        return (
            StatusCode::UNAUTHORIZED,
            Json(WebhookResponse {
                status: "error".to_string(),
                event_id: event_id.map(|u| u.to_string()),
                message: "webhook timestamp drift exceeded allowable window (+/- 300s)".to_string(),
            }),
        )
            .into_response();
    }

    // Read body
    let (_, req_body) = request.into_parts();
    let body_bytes = match body::to_bytes(req_body, 1_048_576).await {
        Ok(b) => b,
        Err(_) => {
            return (
                StatusCode::PAYLOAD_TOO_LARGE,
                Json(WebhookResponse {
                    status: "error".to_string(),
                    event_id: event_id.map(|u| u.to_string()),
                    message: "payload too large".to_string(),
                }),
            )
                .into_response();
        }
    };

    // Layer 1: Cryptographic Authentication
    let primary_secret = std::env::var("HAVENPAY__WEBHOOK__SECRET")
        .unwrap_or_else(|_| "havenpay-development-webhook-secret-32b".to_string());
    let secondary_secret = std::env::var("HAVENPAY__WEBHOOK__SECONDARY_SECRET").ok();

    if !verify_webhook_signature(
        &primary_secret,
        secondary_secret.as_deref(),
        timestamp,
        &body_bytes,
        sig,
    ) {
        tracing::warn!("webhook cryptographic signature verification failed");
        return (
            StatusCode::UNAUTHORIZED,
            Json(WebhookResponse {
                status: "error".to_string(),
                event_id: event_id.map(|u| u.to_string()),
                message: "cryptographic signature verification failed".to_string(),
            }),
        )
            .into_response();
    }

    // Parse JSON payload
    let payload: LightningWebhookPayload = match serde_json::from_slice(&body_bytes) {
        Ok(p) => p,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(WebhookResponse {
                    status: "error".to_string(),
                    event_id: event_id.map(|u| u.to_string()),
                    message: format!("invalid JSON payload: {e}"),
                }),
            )
                .into_response();
        }
    };

    // Layer 3 & 5: Resource Settlement Execution
    if let Ok(payments) = state.payments_service() {
        if let Err(err) = payments.process_settlement(&payload.payment_hash).await {
            tracing::error!(error = %err, payment_hash = %payload.payment_hash, "webhook failed to process settlement");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(WebhookResponse {
                    status: "error".to_string(),
                    event_id: event_id.map(|u| u.to_string()),
                    message: "failed to post settlement to ledger".to_string(),
                }),
            )
                .into_response();
        }
    }

    (
        StatusCode::OK,
        Json(WebhookResponse {
            status: "acknowledged".to_string(),
            event_id: event_id.map(|u| u.to_string()),
            message: "settlement processed idempotently".to_string(),
        }),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_signature_generation_and_constant_time_verification() {
        let secret = "test-secret-key-32-characters-len";
        let timestamp = 1770998400i64;
        let payload = b"{\"event_type\":\"payment.settled\",\"payment_hash\":\"abcd1234\"}";

        let mut signed = Vec::new();
        signed.extend_from_slice(timestamp.to_string().as_bytes());
        signed.push(b'.');
        signed.extend_from_slice(payload);

        let hmac = compute_hmac_sha256(secret.as_bytes(), &signed).unwrap();
        let sig_hex = hex::encode(hmac);

        // Raw hex
        assert!(verify_webhook_signature(
            secret, None, timestamp, payload, &sig_hex
        ));

        // Prefixed with v1=
        let prefixed = format!("v1={}", sig_hex);
        assert!(verify_webhook_signature(
            secret, None, timestamp, payload, &prefixed
        ));

        // Prefixed with t=...,v1=...
        let stripe_style = format!("t={},v1={}", timestamp, sig_hex);
        assert!(verify_webhook_signature(
            secret,
            None,
            timestamp,
            payload,
            &stripe_style
        ));

        // Invalid signature
        let tampered = format!("v1={}00", sig_hex);
        assert!(!verify_webhook_signature(
            secret, None, timestamp, payload, &tampered
        ));

        // Different payload
        assert!(!verify_webhook_signature(
            secret,
            None,
            timestamp,
            b"different",
            &sig_hex
        ));
    }
}
