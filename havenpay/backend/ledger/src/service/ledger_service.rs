//! Primary ledger service — application boundary for accounting operations.

use sqlx::PgPool;
use std::sync::Arc;
use uuid::Uuid;

use crate::{
    domain::{
        account::{Account, AccountId, AccountType},
        entry::{EntryDirection, JournalEntry},
        money::Money,
    },
    repository::{
        account_repo::{AccountRepository, LedgerRepositoryError},
        entry_repo::EntryRepository,
    },
    service::reconciliation::{run_reconciliation, ReconciliationReport},
};

#[derive(Debug, thiserror::Error)]
pub enum LedgerError {
    #[error("account not found: {0}")]
    AccountNotFound(String),
    #[error("invalid entry: {0}")]
    InvalidEntry(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("repository error: {0}")]
    Repository(#[from] LedgerRepositoryError),
    #[error("internal error: {0}")]
    Internal(#[from] anyhow::Error),
}

/// Primary service orchestrating ledger accounts and journal transactions.
#[derive(Clone)]
pub struct LedgerService {
    accounts: Arc<dyn AccountRepository>,
    entries: Arc<dyn EntryRepository>,
    pool: PgPool,
}

impl LedgerService {
    pub fn new(
        accounts: Arc<dyn AccountRepository>,
        entries: Arc<dyn EntryRepository>,
        pool: PgPool,
    ) -> Self {
        Self {
            accounts,
            entries,
            pool,
        }
    }

    /// Create a new account in the chart of accounts.
    pub async fn create_account(
        &self,
        code: String,
        name: String,
        account_type: AccountType,
        currency: String,
    ) -> Result<Account, LedgerError> {
        let account = Account::new(code, name, account_type, currency);
        self.accounts.create(&account).await?;
        tracing::info!(account_id = %account.id, code = %account.code, "created account");
        Ok(account)
    }

    /// List all accounts in the chart of accounts.
    pub async fn list_accounts(&self) -> Result<Vec<Account>, LedgerError> {
        Ok(self.accounts.list_all().await?)
    }

    /// Get or look up the liability account for a specific user.
    pub async fn get_user_account(&self, user_id: Uuid) -> Result<Account, LedgerError> {
        let code = format!("USER_{user_id}");
        match self.accounts.find_by_code(&code).await {
            Ok(account) => Ok(account),
            Err(_) => {
                // Fallback to customer liability account ("2000")
                self.accounts
                    .find_by_code("2000")
                    .await
                    .map_err(|e| match e {
                        LedgerRepositoryError::NotFound => {
                            LedgerError::AccountNotFound("2000".to_string())
                        }
                        other => LedgerError::Repository(other),
                    })
            }
        }
    }

    /// Post an idempotent double-entry transaction.
    ///
    /// If a transaction with `idempotency_key` has already been processed, the
    /// existing `JournalEntry` is returned without re-posting.
    pub async fn post_transaction(
        &self,
        idempotency_key: Uuid,
        description: String,
        lines: Vec<(AccountId, EntryDirection, Money)>,
    ) -> Result<JournalEntry, LedgerError> {
        // 1. Check idempotency
        if let Some(existing) = self
            .entries
            .find_by_idempotency_key(idempotency_key)
            .await?
        {
            tracing::info!(idempotency_key = %idempotency_key, "returning idempotent journal entry");
            return Ok(existing);
        }

        // 2. Validate all accounts exist
        for (account_id, _, _) in &lines {
            self.accounts
                .find_by_id(*account_id)
                .await
                .map_err(|e| match e {
                    LedgerRepositoryError::NotFound => {
                        LedgerError::AccountNotFound(account_id.to_string())
                    }
                    other => LedgerError::Repository(other),
                })?;
        }

        // 3. Create domain JournalEntry (enforces sum(debits) == sum(credits))
        let entry = JournalEntry::create(idempotency_key, description, lines)
            .map_err(LedgerError::InvalidEntry)?;

        // 4. Persist
        self.entries.post_entry(&entry).await?;
        tracing::info!(entry_id = %entry.id, idempotency_key = %idempotency_key, "posted journal entry");

        Ok(entry)
    }

    /// Post an idempotent double-entry transaction with an atomic account balance check.
    pub async fn post_transaction_with_balance_check(
        &self,
        idempotency_key: Uuid,
        description: String,
        lines: Vec<(AccountId, EntryDirection, Money)>,
        checked_account_id: AccountId,
        min_required_balance: i64,
    ) -> Result<JournalEntry, LedgerError> {
        if let Some(existing) = self
            .entries
            .find_by_idempotency_key(idempotency_key)
            .await?
        {
            tracing::info!(idempotency_key = %idempotency_key, "returning idempotent journal entry");
            return Ok(existing);
        }

        for (account_id, _, _) in &lines {
            self.accounts
                .find_by_id(*account_id)
                .await
                .map_err(|e| match e {
                    LedgerRepositoryError::NotFound => {
                        LedgerError::AccountNotFound(account_id.to_string())
                    }
                    other => LedgerError::Repository(other),
                })?;
        }

        let entry = JournalEntry::create(idempotency_key, description, lines)
            .map_err(LedgerError::InvalidEntry)?;

        self.entries
            .post_entry_with_balance_check(&entry, checked_account_id, min_required_balance)
            .await?;
        tracing::info!(entry_id = %entry.id, idempotency_key = %idempotency_key, "posted journal entry with balance check");

        Ok(entry)
    }

    /// Get the projected real-time balance of an account.
    pub async fn get_account_balance(&self, account_id: AccountId) -> Result<Money, LedgerError> {
        Ok(self.entries.get_account_balance(account_id).await?)
    }

    /// Execute a system-wide accounting equation audit.
    pub async fn run_reconciliation(&self) -> Result<ReconciliationReport, LedgerError> {
        run_reconciliation(&self.pool)
            .await
            .map_err(|e| LedgerError::Internal(e.into()))
    }
}
