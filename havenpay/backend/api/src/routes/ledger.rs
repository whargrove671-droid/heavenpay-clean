//! Ledger HTTP routes — chart of accounts, journal entries, balance projections, reconciliation.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    app_state::AppState,
    errors::ApiError,
    middleware::{auth::auth_middleware, rbac::RequireAdmin},
};
use havenpay_ledger::{
    Account, AccountId, AccountType, EntryDirection, JournalEntry, Money,
};

/// Build the ledger router.
pub fn router() -> Router<AppState> {
    let admin_routes = Router::new()
        .route("/v1/ledger/accounts", post(create_account))
        .route("/v1/ledger/entries", post(post_journal_entry))
        .route("/v1/ledger/reconcile", get(run_reconciliation))
        .route_layer(axum::middleware::from_fn(crate::middleware::idempotency::idempotency_middleware));

    let user_routes = Router::new()
        .route("/v1/ledger/accounts", get(list_accounts))
        .route("/v1/ledger/accounts/:id/balance", get(get_account_balance));

    user_routes
        .merge(admin_routes)
        .route_layer(axum::middleware::from_fn(auth_middleware))
}

// Request / Response DTOs

#[derive(Debug, Deserialize)]
struct CreateAccountRequest {
    code: String,
    name: String,
    account_type: String,
    currency: String,
}

#[derive(Debug, Deserialize)]
struct PostJournalEntryRequest {
    idempotency_key: Uuid,
    description: String,
    lines: Vec<EntryLineInput>,
}

#[derive(Debug, Deserialize)]
struct EntryLineInput {
    account_id: Uuid,
    direction: String,
    amount_minor: i64,
}

#[derive(Debug, Serialize)]
struct BalanceResponse {
    account_id: String,
    balance_minor: i64,
}

// Handlers

async fn list_accounts(
    State(state): State<AppState>,
) -> Result<Json<Vec<Account>>, ApiError> {
    let accounts = state
        .ledger_service()?
        .list_accounts()
        .await
        .map_err(|e| ApiError::internal(e))?;

    Ok(Json(accounts))
}

async fn create_account(
    _admin: RequireAdmin,
    State(state): State<AppState>,
    Json(body): Json<CreateAccountRequest>,
) -> Result<(StatusCode, Json<Account>), ApiError> {
    let account_type = match body.account_type.as_str() {
        "asset" => AccountType::Asset,
        "liability" => AccountType::Liability,
        "equity" => AccountType::Equity,
        "revenue" => AccountType::Revenue,
        "expense" => AccountType::Expense,
        other => return Err(ApiError::invalid_request(format!("invalid account_type: {other}"))),
    };

    let account = state
        .ledger_service()?
        .create_account(body.code, body.name, account_type, body.currency)
        .await
        .map_err(|e| ApiError::internal(e))?;

    Ok((StatusCode::CREATED, Json(account)))
}

async fn post_journal_entry(
    _admin: RequireAdmin,
    State(state): State<AppState>,
    Json(body): Json<PostJournalEntryRequest>,
) -> Result<(StatusCode, Json<JournalEntry>), ApiError> {
    let mut parsed_lines = Vec::with_capacity(body.lines.len());
    for line in body.lines {
        let direction = match line.direction.as_str() {
            "debit" => EntryDirection::Debit,
            "credit" => EntryDirection::Credit,
            other => return Err(ApiError::invalid_request(format!("invalid line direction: {other}"))),
        };
        parsed_lines.push((
            AccountId(line.account_id),
            direction,
            Money::new(line.amount_minor),
        ));
    }

    let entry = state
        .ledger_service()?
        .post_transaction(body.idempotency_key, body.description, parsed_lines)
        .await
        .map_err(|e| ApiError::internal(e))?;

    Ok((StatusCode::CREATED, Json(entry)))
}

async fn get_account_balance(
    State(state): State<AppState>,
    Path(account_id_str): Path<String>,
) -> Result<Json<BalanceResponse>, ApiError> {
    let uuid = account_id_str
        .parse::<Uuid>()
        .map_err(|_| ApiError::invalid_request("invalid account UUID"))?;

    let balance = state
        .ledger_service()?
        .get_account_balance(AccountId(uuid))
        .await
        .map_err(|e| ApiError::internal(e))?;

    Ok(Json(BalanceResponse {
        account_id: account_id_str,
        balance_minor: balance.amount_minor,
    }))
}

async fn run_reconciliation(
    _admin: RequireAdmin,
    State(state): State<AppState>,
) -> Result<Json<havenpay_ledger::service::reconciliation::ReconciliationReport>, ApiError> {
    let report = state
        .ledger_service()?
        .run_reconciliation()
        .await
        .map_err(|e| ApiError::internal(e))?;

    Ok(Json(report))
}
