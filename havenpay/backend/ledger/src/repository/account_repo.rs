//! Account repository — port (trait) and Postgres adapter.

use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::account::{Account, AccountId, AccountType};

#[derive(Debug, thiserror::Error)]
pub enum LedgerRepositoryError {
    #[error("not found")]
    NotFound,
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

/// Port: account persistence operations.
#[async_trait]
pub trait AccountRepository: Send + Sync {
    async fn create(&self, account: &Account) -> Result<(), LedgerRepositoryError>;
    async fn find_by_id(&self, id: AccountId) -> Result<Account, LedgerRepositoryError>;
    async fn find_by_code(&self, code: &str) -> Result<Account, LedgerRepositoryError>;
    async fn list_all(&self) -> Result<Vec<Account>, LedgerRepositoryError>;
}

/// Postgres adapter for `AccountRepository`.
pub struct PgAccountRepository {
    pool: PgPool,
}

impl PgAccountRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct AccountRow {
    id: Uuid,
    code: String,
    name: String,
    account_type: String,
    currency: String,
    created_at: chrono::DateTime<chrono::Utc>,
}

impl TryFrom<AccountRow> for Account {
    type Error = LedgerRepositoryError;

    fn try_from(row: AccountRow) -> Result<Self, Self::Error> {
        let account_type = match row.account_type.as_str() {
            "asset" => AccountType::Asset,
            "liability" => AccountType::Liability,
            "equity" => AccountType::Equity,
            "revenue" => AccountType::Revenue,
            "expense" => AccountType::Expense,
            other => {
                return Err(LedgerRepositoryError::Database(sqlx::Error::Decode(
                    format!("unknown account type: {other}").into(),
                )))
            }
        };

        Ok(Account {
            id: AccountId(row.id),
            code: row.code,
            name: row.name,
            account_type,
            currency: row.currency,
            created_at: row.created_at,
        })
    }
}

#[async_trait]
impl AccountRepository for PgAccountRepository {
    async fn create(&self, account: &Account) -> Result<(), LedgerRepositoryError> {
        sqlx::query!(
            r#"
            INSERT INTO accounts (id, code, name, type, currency, created_at)
            VALUES ($1, $2, $3, $4, $5, $6)
            "#,
            account.id.0,
            account.code,
            account.name,
            account.account_type.as_str(),
            account.currency,
            account.created_at,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref db_err) if db_err.is_unique_violation() => {
                LedgerRepositoryError::Conflict(format!("account code '{}' already exists", account.code))
            }
            other => LedgerRepositoryError::Database(other),
        })?;

        Ok(())
    }

    async fn find_by_id(&self, id: AccountId) -> Result<Account, LedgerRepositoryError> {
        let row = sqlx::query_as!(
            AccountRow,
            r#"
            SELECT id, code, name, type as account_type, currency, created_at
            FROM accounts
            WHERE id = $1
            "#,
            id.0,
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or(LedgerRepositoryError::NotFound)?;

        row.try_into()
    }

    async fn find_by_code(&self, code: &str) -> Result<Account, LedgerRepositoryError> {
        let row = sqlx::query_as!(
            AccountRow,
            r#"
            SELECT id, code, name, type as account_type, currency, created_at
            FROM accounts
            WHERE code = $1
            "#,
            code,
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or(LedgerRepositoryError::NotFound)?;

        row.try_into()
    }

    async fn list_all(&self) -> Result<Vec<Account>, LedgerRepositoryError> {
        let rows = sqlx::query_as!(
            AccountRow,
            r#"
            SELECT id, code, name, type as account_type, currency, created_at
            FROM accounts
            ORDER BY code ASC
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(|r| r.try_into()).collect()
    }
}
