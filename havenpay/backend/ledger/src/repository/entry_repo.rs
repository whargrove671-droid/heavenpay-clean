// Copyright (c) 2026 HavenPay Technologies Limited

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

    /// Post an entry within an externally-managed transaction.
    async fn post_entry_in_tx(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        entry: &JournalEntry,
    ) -> Result<(), LedgerRepositoryError>;

    /// Atomically check idempotency and insert the entry.
    ///
    /// Returns `Ok(None)` if the entry was inserted successfully.
    /// Returns `Ok(Some(existing))` if an entry with the same idempotency key
    /// was already committed.
    ///
    /// The Postgres implementation wraps the check + insert in a single
    /// transaction with `FOR SHARE` row-locking, eliminating the TOCTOU
    /// race between `find_by_idempotency_key` and `post_entry`.
    async fn post_entry_idempotent(
        &self,
        entry: &JournalEntry,
    ) -> Result<Option<JournalEntry>, LedgerRepositoryError>;

    async fn find_by_id(&self, id: EntryId) -> Result<JournalEntry, LedgerRepositoryError>;

    async fn find_by_idempotency_key(
        &self,
        idempotency_key: Uuid,
    ) -> Result<Option<JournalEntry>, LedgerRepositoryError>;

    /// Find by idempotency key within a transaction (uses FOR SHARE lock).
    async fn find_by_idempotency_key_in_tx(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        idempotency_key: Uuid,
    ) -> Result<Option<JournalEntry>, LedgerRepositoryError>;

    async fn get_account_balance(
        &self,
        account_id: AccountId,
    ) -> Result<Money, LedgerRepositoryError>;

    async fn post_entry_with_balance_check(
        &self,
        entry: &JournalEntry,
        checked_account_id: AccountId,
        min_required_balance: i64,
    ) -> Result<(), LedgerRepositoryError>;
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

use sqlx::Row;

#[async_trait]
impl EntryRepository for PgEntryRepository {
    async fn post_entry(&self, entry: &JournalEntry) -> Result<(), LedgerRepositoryError> {
        let mut tx = self.pool.begin().await?;
        self.post_entry_in_tx(&mut tx, entry).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn post_entry_in_tx(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        entry: &JournalEntry,
    ) -> Result<(), LedgerRepositoryError> {
        // 1. Insert header
        sqlx::query(
            r#"
            INSERT INTO journal_entries (id, idempotency_key, description, created_at)
            VALUES ($1, $2, $3, $4)
            "#,
        )
        .bind(entry.id.0)
        .bind(entry.idempotency_key)
        .bind(&entry.description)
        .bind(entry.created_at)
        .execute(&mut **tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref db_err) if db_err.is_unique_violation() => {
                LedgerRepositoryError::Conflict(format!(
                    "idempotency key '{}' already processed",
                    entry.idempotency_key
                ))
            }
            other => LedgerRepositoryError::from(other),
        })?;

        // 2. Insert lines
        for line in &entry.lines {
            sqlx::query(
                r#"
                INSERT INTO entry_lines (id, entry_id, account_id, direction, amount_minor, created_at)
                VALUES ($1, $2, $3, $4, $5, $6)
                "#,
            )
            .bind(line.id)
            .bind(line.entry_id.0)
            .bind(line.account_id.0)
            .bind(line.direction.as_str())
            .bind(line.amount.amount_minor)
            .bind(entry.created_at)
            .execute(&mut **tx)
            .await?;
        }

        Ok(())
    }

    async fn post_entry_idempotent(
        &self,
        entry: &JournalEntry,
    ) -> Result<Option<JournalEntry>, LedgerRepositoryError> {
        let mut tx = self.pool.begin().await?;

        // Check for existing entry inside the transaction (FOR SHARE lock).
        if let Some(existing) = self
            .find_by_idempotency_key_in_tx(&mut tx, entry.idempotency_key)
            .await?
        {
            tx.rollback().await.ok();
            return Ok(Some(existing));
        }

        // Insert inside the same transaction.
        match self.post_entry_in_tx(&mut tx, entry).await {
            Ok(()) => {
                tx.commit().await?;
                Ok(None) // Successfully inserted
            }
            Err(LedgerRepositoryError::Conflict(_)) => {
                // Lost the race — fetch and return the winner's entry.
                tx.rollback().await.ok();
                let existing = self
                    .find_by_idempotency_key(entry.idempotency_key)
                    .await?;
                Ok(existing.or(None))
            }
            Err(e) => {
                tx.rollback().await.ok();
                Err(e)
            }
        }
    }

    async fn find_by_id(&self, id: EntryId) -> Result<JournalEntry, LedgerRepositoryError> {
        let entry_row = sqlx::query(
            r#"
            SELECT id, idempotency_key, description, created_at
            FROM journal_entries
            WHERE id = $1
            "#,
        )
        .bind(id.0)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(LedgerRepositoryError::NotFound)?;

        let line_rows = sqlx::query(
            r#"
            SELECT id, entry_id, account_id, direction, amount_minor
            FROM entry_lines
            WHERE entry_id = $1
            "#,
        )
        .bind(id.0)
        .fetch_all(&self.pool)
        .await?;

        let lines = line_rows
            .into_iter()
            .map(|r| {
                let dir_str: String = r.get("direction");
                let direction = match dir_str.as_str() {
                    "debit" => EntryDirection::Debit,
                    _ => EntryDirection::Credit,
                };
                EntryLine {
                    id: r.get("id"),
                    entry_id: EntryId(r.get("entry_id")),
                    account_id: AccountId(r.get("account_id")),
                    direction,
                    amount: Money::new(r.get("amount_minor")),
                }
            })
            .collect();

        Ok(JournalEntry {
            id: EntryId(entry_row.get("id")),
            idempotency_key: entry_row.get("idempotency_key"),
            description: entry_row.get("description"),
            lines,
            created_at: entry_row.get("created_at"),
        })
    }

    async fn find_by_idempotency_key(
        &self,
        idempotency_key: Uuid,
    ) -> Result<Option<JournalEntry>, LedgerRepositoryError> {
        let entry_row = sqlx::query(
            r#"
            SELECT id
            FROM journal_entries
            WHERE idempotency_key = $1
            "#,
        )
        .bind(idempotency_key)
        .fetch_optional(&self.pool)
        .await?;

        match entry_row {
            Some(row) => {
                let entry_id: Uuid = row.get("id");
                Ok(Some(self.find_by_id(EntryId(entry_id)).await?))
            }
            None => Ok(None),
        }
    }

    async fn find_by_idempotency_key_in_tx(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        idempotency_key: Uuid,
    ) -> Result<Option<JournalEntry>, LedgerRepositoryError> {
        let entry_row = sqlx::query(
            r#"
            SELECT id, idempotency_key, description, created_at
            FROM journal_entries
            WHERE idempotency_key = $1
            FOR SHARE
            "#,
        )
        .bind(idempotency_key)
        .fetch_optional(&mut **tx)
        .await?;

        match entry_row {
            Some(entry_row) => {
                let entry_id: Uuid = entry_row.get("id");

                let line_rows = sqlx::query(
                    r#"
                    SELECT id, entry_id, account_id, direction, amount_minor
                    FROM entry_lines
                    WHERE entry_id = $1
                    "#,
                )
                .bind(entry_id)
                .fetch_all(&mut **tx)
                .await?;

                let lines = line_rows
                    .into_iter()
                    .map(|r| {
                        let dir_str: String = r.get("direction");
                        let direction = match dir_str.as_str() {
                            "debit" => EntryDirection::Debit,
                            _ => EntryDirection::Credit,
                        };
                        EntryLine {
                            id: r.get("id"),
                            entry_id: EntryId(r.get("entry_id")),
                            account_id: AccountId(r.get("account_id")),
                            direction,
                            amount: Money::new(r.get("amount_minor")),
                        }
                    })
                    .collect();

                Ok(Some(JournalEntry {
                    id: EntryId(entry_row.get("id")),
                    idempotency_key: entry_row.get("idempotency_key"),
                    description: entry_row.get("description"),
                    lines,
                    created_at: entry_row.get("created_at"),
                }))
            }
            None => Ok(None),
        }
    }

    async fn get_account_balance(
        &self,
        account_id: AccountId,
    ) -> Result<Money, LedgerRepositoryError> {
        // Query account type first
        let account_row = sqlx::query(
            r#"
            SELECT type FROM accounts WHERE id = $1
            "#,
        )
        .bind(account_id.0)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(LedgerRepositoryError::NotFound)?;

        let sum_row = sqlx::query(
            r#"
            SELECT
                COALESCE(SUM(CASE WHEN direction = 'debit' THEN amount_minor ELSE 0 END), 0) as total_debit,
                COALESCE(SUM(CASE WHEN direction = 'credit' THEN amount_minor ELSE 0 END), 0) as total_credit
            FROM entry_lines
            WHERE account_id = $1
            "#,
        )
        .bind(account_id.0)
        .fetch_one(&self.pool)
        .await?;

        let total_debit: i64 = sum_row.get("total_debit");
        let total_credit: i64 = sum_row.get("total_credit");
        let account_type: String = account_row.get("type");

        let balance = match account_type.as_str() {
            "asset" | "expense" => total_debit - total_credit,
            _ => total_credit - total_debit,
        };

        Ok(Money::new(balance))
    }

    async fn post_entry_with_balance_check(
        &self,
        entry: &JournalEntry,
        checked_account_id: AccountId,
        min_required_balance: i64,
    ) -> Result<(), LedgerRepositoryError> {
        let mut tx = self.pool.begin().await?;

        // Lock account row for update to serialize balance checks & updates
        let account_row = sqlx::query(
            r#"
            SELECT type FROM accounts WHERE id = $1 FOR UPDATE
            "#,
        )
        .bind(checked_account_id.0)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(LedgerRepositoryError::NotFound)?;

        let sum_row = sqlx::query(
            r#"
            SELECT
                COALESCE(SUM(CASE WHEN direction = 'debit' THEN amount_minor ELSE 0 END), 0) as total_debit,
                COALESCE(SUM(CASE WHEN direction = 'credit' THEN amount_minor ELSE 0 END), 0) as total_credit
            FROM entry_lines
            WHERE account_id = $1
            "#,
        )
        .bind(checked_account_id.0)
        .fetch_one(&mut *tx)
        .await?;

        let total_debit: i64 = sum_row.get("total_debit");
        let total_credit: i64 = sum_row.get("total_credit");
        let account_type: String = account_row.get("type");

        let current_balance = match account_type.as_str() {
            "asset" | "expense" => total_debit - total_credit,
            _ => total_credit - total_debit,
        };

        if current_balance < min_required_balance {
            tx.rollback().await?;
            return Err(LedgerRepositoryError::Conflict(format!(
                "insufficient balance: available {}, required {}",
                current_balance, min_required_balance
            )));
        }

        self.post_entry_in_tx(&mut tx, entry).await?;

        tx.commit().await?;
        Ok(())
    }
}
