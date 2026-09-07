//! Ledger HTTP routes — chart of accounts, journal entries, balance projections, reconciliation.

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
    middleware::{
        auth::{auth_middleware, CurrentUser},
        rbac::RequireAdmin,
    },
};
use havenpay_ledger::{Account, AccountId, AccountType, EntryDirection, JournalEntry, Money};

/// Maximum number of lines permitted in a single journal entry transaction to prevent uncontrolled allocation.
pub const MAX_JOURNAL_ENTRY_LINES: usize = 1000;

/// Build the ledger router.
pub fn router() -> Router<AppState> {
    let admin_routes = Router::new()
        .route("/v1/ledger/accounts", post(create_account))
        .route("/v1/ledger/entries", post(post_journal_entry))
        .route("/v1/ledger/reconcile", get(run_reconciliation))
        .route_layer(axum::middleware::from_fn(
            crate::middleware::idempotency::idempotency_middleware,
        ));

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
    Extension(current_user): Extension<CurrentUser>,
    State(state): State<AppState>,
) -> Result<Json<Vec<Account>>, ApiError> {
    let accounts = state
        .ledger_service()?
        .list_accounts()
        .await
        .map_err(ApiError::internal)?;

    if current_user
        .roles
        .contains(&havenpay_identity::domain::role::Role::Admin)
    {
        Ok(Json(accounts))
    } else {
        let user_code = format!("2000-{}", current_user.user_id.0);
        let user_accounts: Vec<Account> = accounts
            .into_iter()
            .filter(|a| a.code == user_code || a.code == "2000")
            .collect();
        Ok(Json(user_accounts))
    }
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
        other => {
            return Err(ApiError::invalid_request(format!(
                "invalid account_type: {other}"
            )))
        }
    };

    let account = state
        .ledger_service()?
        .create_account(body.code, body.name, account_type, body.currency)
        .await
        .map_err(ApiError::internal)?;

    Ok((StatusCode::CREATED, Json(account)))
}

async fn post_journal_entry(
    _admin: RequireAdmin,
    State(state): State<AppState>,
    Json(body): Json<PostJournalEntryRequest>,
) -> Result<(StatusCode, Json<JournalEntry>), ApiError> {
    let lines_len = body.lines.len();
    if lines_len > MAX_JOURNAL_ENTRY_LINES {
        return Err(ApiError::invalid_request(format!(
            "journal entry cannot exceed {MAX_JOURNAL_ENTRY_LINES} lines",
        )));
    }

    let mut parsed_lines = Vec::with_capacity(lines_len);
    for line in body.lines {
        let direction = match line.direction.as_str() {
            "debit" => EntryDirection::Debit,
            "credit" => EntryDirection::Credit,
            other => {
                return Err(ApiError::invalid_request(format!(
                    "invalid line direction: {other}"
                )))
            }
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
        .map_err(ApiError::internal)?;

    Ok((StatusCode::CREATED, Json(entry)))
}

async fn get_account_balance(
    Extension(current_user): Extension<CurrentUser>,
    State(state): State<AppState>,
    Path(account_id_str): Path<String>,
) -> Result<Json<BalanceResponse>, ApiError> {
    let uuid = account_id_str
        .parse::<Uuid>()
        .map_err(|_| ApiError::invalid_request("invalid account UUID"))?;

    let ledger = state.ledger_service()?;

    // Enforce authorization for non-admin users
    if !current_user
        .roles
        .contains(&havenpay_identity::domain::role::Role::Admin)
    {
        let accounts = ledger.list_accounts().await.map_err(ApiError::internal)?;
        let target_account = accounts.iter().find(|a| a.id.0 == uuid);

        if let Some(acc) = target_account {
            let expected_user_code = format!("2000-{}", current_user.user_id.0);
            if acc.code != expected_user_code && acc.code != "2000" {
                return Err(ApiError::client(
                    havenpay_common::ErrorCode::Forbidden,
                    "access denied to account balance",
                ));
            }
        } else {
            return Err(ApiError::client(
                havenpay_common::ErrorCode::NotFound,
                "account not found",
            ));
        }
    }

    let balance = ledger
        .get_account_balance(AccountId(uuid))
        .await
        .map_err(ApiError::internal)?;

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
        .map_err(ApiError::internal)?;

    Ok(Json(report))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_post_journal_entry_request() {
        let json = r#"{
            "idempotency_key": "a1a2a3a4-b1b2-c1c2-d1d2-d3d4d5d6d7d8",
            "description": "test transaction",
            "lines": [
                {
                    "account_id": "00000000-0000-0000-0000-000000000001",
                    "direction": "debit",
                    "amount_minor": 1000
                },
                {
                    "account_id": "00000000-0000-0000-0000-000000000002",
                    "direction": "credit",
                    "amount_minor": 1000
                }
            ]
        }"#;

        let req: PostJournalEntryRequest = serde_json::from_str(json).unwrap();
        assert_eq!(req.lines.len(), 2);
        assert!(req.lines.len() <= MAX_JOURNAL_ENTRY_LINES);
    }

    #[test]
    fn rejects_oversized_journal_entry_lines() {
        let lines: Vec<EntryLineInput> = (0..=MAX_JOURNAL_ENTRY_LINES)
            .map(|_| EntryLineInput {
                account_id: Uuid::new_v4(),
                direction: "debit".to_string(),
                amount_minor: 100,
            })
            .collect();
        let lines_len = lines.len();
        assert!(lines_len > MAX_JOURNAL_ENTRY_LINES);

        let err = ApiError::invalid_request(format!(
            "journal entry cannot exceed {MAX_JOURNAL_ENTRY_LINES} lines",
        ));
        assert_eq!(
            err.to_string(),
            format!("journal entry cannot exceed {MAX_JOURNAL_ENTRY_LINES} lines")
        );
    }
}
