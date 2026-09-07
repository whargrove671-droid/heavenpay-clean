// Copyright (c) 2026 HavenPay Technologies Limited

//! Lightning payment HTTP routes — invoice creation, status lookup, outbound payments, history.

use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    app_state::AppState,
    errors::ApiError,
    middleware::auth::{auth_middleware, CurrentUser},
};
use havenpay_payments::{Invoice, Payment};

/// Build the payments router.
/// Build the payments router.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/v1/payments/invoices", post(create_invoice))
        .route("/v1/payments/invoices/:hash", get(get_invoice))
        .route("/v1/payments/pay", post(send_payment))
        .route("/v1/payments/history", get(get_payment_history))
        .route_layer(axum::middleware::from_fn(
            crate::middleware::idempotency::idempotency_middleware,
        ))
        .route_layer(axum::middleware::from_fn(auth_middleware))
}

// Request / Response DTOs

#[derive(Debug, Deserialize)]
struct CreateInvoiceRequest {
    amount_msat: u64,
    description: String,
    expiry_secs: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct SendPaymentRequest {
    bolt11: String,
    amount_msat: u64,
    idempotency_key: Uuid,
}

#[derive(Debug, Serialize)]
struct HistoryResponse {
    invoices: Vec<Invoice>,
    payments: Vec<Payment>,
}

// Handlers

async fn create_invoice(
    State(state): State<AppState>,
    Extension(current_user): Extension<CurrentUser>,
    Json(body): Json<CreateInvoiceRequest>,
) -> Result<(StatusCode, Json<Invoice>), ApiError> {
    if body.amount_msat < 1000 {
        return Err(ApiError::invalid_request(
            "deposit invoice amount must be at least 1,000 msat (1 satoshi)",
        ));
    }
    if body.amount_msat > 2_100_000_000_000_000_000 {
        return Err(ApiError::invalid_request(
            "deposit invoice amount exceeds maximum monetary limit",
        ));
    }

    let expiry = body.expiry_secs.unwrap_or(3600); // 1 hour default

    let invoice = state
        .payments_service()?
        .create_deposit_invoice(
            current_user.user_id.0,
            body.amount_msat,
            body.description,
            expiry,
        )
        .await
        .map_err(ApiError::internal)?;

    Ok((StatusCode::CREATED, Json(invoice)))
}

async fn get_invoice(
    State(state): State<AppState>,
    Extension(current_user): Extension<CurrentUser>,
    Path(hash): Path<String>,
) -> Result<Json<Invoice>, ApiError> {
    let invoice = state
        .payments_service()?
        .get_invoice(&hash)
        .await
        .map_err(ApiError::internal)?;

    if invoice.user_id != current_user.user_id.0 {
        return Err(ApiError::client(
            havenpay_common::ErrorCode::Forbidden,
            "access denied to requested invoice".to_string(),
        ));
    }

    Ok(Json(invoice))
}

async fn send_payment(
    State(state): State<AppState>,
    Extension(current_user): Extension<CurrentUser>,
    Json(body): Json<SendPaymentRequest>,
) -> Result<(StatusCode, Json<Payment>), ApiError> {
    if body.amount_msat < 1000 {
        return Err(ApiError::invalid_request(
            "payment amount must be at least 1,000 msat (1 satoshi)",
        ));
    }
    if body.amount_msat > 2_100_000_000_000_000_000 {
        return Err(ApiError::invalid_request(
            "payment amount exceeds maximum monetary limit",
        ));
    }

    // HAVEN-HIGH-02 & SEC-08: Enforce ledger liability balance check on isolated user account
    if let Ok(ledger) = state.ledger_service() {
        let user_id = current_user.user_id.0;
        let account = ledger
            .get_or_create_user_account(user_id)
            .await
            .map_err(ApiError::internal)?;
        let balance_sats = ledger
            .get_account_balance(account.id)
            .await
            .map(|m| m.amount_minor)
            .unwrap_or(0);
        let req_sats = (body.amount_msat / 1000) as i64;
        let max_fee_sats = req_sats / 100 + 10; // 1% max estimated fee + 10 sat buffer
        if balance_sats < (req_sats + max_fee_sats) {
            return Err(ApiError::client(
                havenpay_common::ErrorCode::InsufficientFunds,
                "insufficient liability account balance for payout including estimated fees"
                    .to_string(),
            ));
        }
    }

    let payment = state
        .payments_service()?
        .send_payment(
            current_user.user_id.0,
            body.bolt11,
            body.amount_msat,
            body.idempotency_key,
        )
        .await
        .map_err(|e| match e {
            havenpay_payments::service::payment_service::PaymentServiceError::Conflict(msg) => {
                ApiError::client(havenpay_common::ErrorCode::Conflict, msg)
            }
            other => ApiError::internal(other),
        })?;

    Ok((StatusCode::CREATED, Json(payment)))
}

async fn get_payment_history(
    State(state): State<AppState>,
    Extension(current_user): Extension<CurrentUser>,
) -> Result<Json<HistoryResponse>, ApiError> {
    let invoices = state
        .payments_service()?
        .list_user_invoices(current_user.user_id.0)
        .await
        .map_err(ApiError::internal)?;

    let payments = state
        .payments_service()?
        .list_user_payments(current_user.user_id.0)
        .await
        .map_err(ApiError::internal)?;

    Ok(Json(HistoryResponse { invoices, payments }))
}
