//! Journal entry repository — port (trait) and Postgres adapter.

use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    domain::{
        account::AccountId,
        entry::{EntryDirection, EntryId, EntryLine, JournalEntry},
        money::Money,
    },
    repository::account_repo::LedgerRepositoryError,
};

/// Port: journal entry persistence operations.
#[async_trait]
pub trait EntryRepository: Send + Sync {
    async fn post_entry(&self, entry: &JournalEntry) -> Result<(), LedgerRepositoryError>;
    async fn find_by_id(&self, id: EntryId) -> Result<JournalEntry, LedgerRepositoryError>;
    async fn find_by_idempotency_key(
        &self,
        idempotency_key: Uuid,
    ) -> Result<Option<JournalEntry>, LedgerRepositoryError>;
    async fn get_account_balance(
        &self,
        account_id: AccountId,
    ) -> Result<Money, LedgerRepositoryError>;
}

/// Postgres adapter for `EntryRepository`.
pub struct PgEntryRepository {
    pool: PgPool,
}

impl PgEntryRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl EntryRepository for PgEntryRepository {
    async fn post_entry(&self, entry: &JournalEntry) -> Result<(), LedgerRepositoryError> {
        let mut tx = self.pool.begin().await?;

        // 1. Insert header
        sqlx::query!(
            r#"
            INSERT INTO journal_entries (id, idempotency_key, description, created_at)
            VALUES ($1, $2, $3, $4)
            "#,
            entry.id.0,
            entry.idempotency_key,
            entry.description,
            entry.created_at,
        )
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref db_err) if db_err.is_unique_violation() => {
                LedgerRepositoryError::Conflict(format!(
                    "idempotency key '{}' already processed",
                    entry.idempotency_key
                ))
            }
            other => LedgerRepositoryError::Database(other),
        })?;

        // 2. Insert lines
        for line in &entry.lines {
            sqlx::query!(
                r#"
                INSERT INTO entry_lines (id, entry_id, account_id, direction, amount_minor, created_at)
                VALUES ($1, $2, $3, $4, $5, $6)
                "#,
                line.id,
                line.entry_id.0,
                line.account_id.0,
                line.direction.as_str(),
                line.amount.amount_minor,
                entry.created_at,
            )
            .execute(&mut *tx)
            .await?;
        }

        tx.commit().await?;
        Ok(())
    }

    async fn find_by_id(&self, id: EntryId) -> Result<JournalEntry, LedgerRepositoryError> {
        let entry_row = sqlx::query!(
            r#"
            SELECT id, idempotency_key, description, created_at
            FROM journal_entries
            WHERE id = $1
            "#,
            id.0,
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or(LedgerRepositoryError::NotFound)?;

        let line_rows = sqlx::query!(
            r#"
            SELECT id, entry_id, account_id, direction, amount_minor
            FROM entry_lines
            WHERE entry_id = $1
            "#,
            id.0,
        )
        .fetch_all(&self.pool)
        .await?;

        let lines = line_rows
            .into_iter()
            .map(|r| {
                let direction = match r.direction.as_str() {
                    "debit" => EntryDirection::Debit,
                    _ => EntryDirection::Credit,
                };
                EntryLine {
                    id: r.id,
                    entry_id: EntryId(r.entry_id),
                    account_id: AccountId(r.account_id),
                    direction,
                    amount: Money::new(r.amount_minor),
                }
            })
            .collect();

        Ok(JournalEntry {
            id: EntryId(entry_row.id),
            idempotency_key: entry_row.idempotency_key,
            description: entry_row.description,
            lines,
            created_at: entry_row.created_at,
        })
    }

    async fn find_by_idempotency_key(
        &self,
        idempotency_key: Uuid,
    ) -> Result<Option<JournalEntry>, LedgerRepositoryError> {
        let entry_row = sqlx::query!(
            r#"
            SELECT id
            FROM journal_entries
            WHERE idempotency_key = $1
            "#,
            idempotency_key,
        )
        .fetch_optional(&self.pool)
        .await?;

        match entry_row {
            Some(row) => Ok(Some(self.find_by_id(EntryId(row.id)).await?)),
            None => Ok(None),
        }
    }

    async fn get_account_balance(
        &self,
        account_id: AccountId,
    ) -> Result<Money, LedgerRepositoryError> {
        // Query account type first
        let account_row = sqlx::query!(
            r#"
            SELECT type FROM accounts WHERE id = $1
            "#,
            account_id.0,
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or(LedgerRepositoryError::NotFound)?;

        let sum_row = sqlx::query!(
            r#"
            SELECT
                COALESCE(SUM(CASE WHEN direction = 'debit' THEN amount_minor ELSE 0 END), 0) as total_debit,
                COALESCE(SUM(CASE WHEN direction = 'credit' THEN amount_minor ELSE 0 END), 0) as total_credit
            FROM entry_lines
            WHERE account_id = $1
            "#,
            account_id.0,
        )
        .fetch_one(&self.pool)
        .await?;

        let total_debit = sum_row.total_debit.unwrap_or(0);
        let total_credit = sum_row.total_credit.unwrap_or(0);

        let balance = match account_row.r#type.as_str() {
            "asset" | "expense" => total_debit - total_credit,
            _ => total_credit - total_debit,
        };

        Ok(Money::new(balance))
    }
}
