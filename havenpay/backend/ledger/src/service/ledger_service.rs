// Copyright (c) 2026 HavenPay Technologies Limited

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

    /// Get the liability account for a specific user.
    pub async fn get_user_account(&self, user_id: Uuid) -> Result<Account, LedgerError> {
        let code = format!("2000-{}", user_id);
        match self.accounts.find_by_code(&code).await {
            Ok(account) => Ok(account),
            Err(_) => {
                // Secondary check for legacy USER_ prefix
                let legacy_code = format!("USER_{user_id}");
                self.accounts
                    .find_by_code(&legacy_code)
                    .await
                    .map_err(|e| match e {
                        LedgerRepositoryError::NotFound => LedgerError::AccountNotFound(code),
                        other => LedgerError::Repository(other),
                    })
            }
        }
    }

    /// Get or atomically create the liability account for a specific user.
    pub async fn get_or_create_user_account(&self, user_id: Uuid) -> Result<Account, LedgerError> {
        let code = format!("2000-{}", user_id);
        match self.accounts.find_by_code(&code).await {
            Ok(account) => Ok(account),
            Err(LedgerRepositoryError::NotFound) => {
                let name = format!("Customer Liability - {}", user_id);
                match self
                    .create_account(
                        code.clone(),
                        name,
                        AccountType::Liability,
                        "SAT".to_string(),
                    )
                    .await
                {
                    Ok(account) => Ok(account),
                    Err(LedgerError::Conflict(_)) => {
                        // Concurrent creation race: fetch existing account
                        self.accounts
                            .find_by_code(&code)
                            .await
                            .map_err(|e| match e {
                                LedgerRepositoryError::NotFound => {
                                    LedgerError::AccountNotFound(code)
                                }
                                other => LedgerError::Repository(other),
                            })
                    }
                    Err(err) => Err(err),
                }
            }
            Err(other) => Err(LedgerError::Repository(other)),
        }
    }

    /// Post an idempotent double-entry transaction.
    ///
    /// The idempotency check and insert are performed atomically by
    /// `EntryRepository::post_entry_idempotent`, which eliminates the
    /// TOCTOU race where concurrent requests could both pass the
    /// check before either inserts.
    pub async fn post_transaction(
        &self,
        idempotency_key: Uuid,
        description: String,
        lines: Vec<(AccountId, EntryDirection, Money)>,
    ) -> Result<JournalEntry, LedgerError> {
        // 1. Validate all accounts exist (read-only, no race concern)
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

        // 2. Create domain JournalEntry (enforces sum(debits) == sum(credits))
        let entry = JournalEntry::create(idempotency_key, description, lines)
            .map_err(LedgerError::InvalidEntry)?;

        // 3. Atomic idempotency check + insert
        match self.entries.post_entry_idempotent(&entry).await? {
            Some(existing) => {
                tracing::info!(idempotency_key = %idempotency_key, "returning idempotent journal entry");
                Ok(existing)
            }
            None => {
                tracing::info!(entry_id = %entry.id, idempotency_key = %idempotency_key, "posted journal entry");
                Ok(entry)
            }
        }
    }

    /// Post an idempotent double-entry transaction with an atomic account balance check.
    ///
    /// Like `post_transaction`, the idempotency check and insert are wrapped
    /// in a single DB transaction.  The balance check is delegated to the
    /// repository's `post_entry_with_balance_check` which uses `SELECT ... FOR UPDATE`
    /// to serialize concurrent balance-dependent operations.
    pub async fn post_transaction_with_balance_check(
        &self,
        idempotency_key: Uuid,
        description: String,
        lines: Vec<(AccountId, EntryDirection, Money)>,
        checked_account_id: AccountId,
        min_required_balance: i64,
    ) -> Result<JournalEntry, LedgerError> {
        // 1. Check idempotency first (fast path, avoids unnecessary validation)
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

        // 3. Create domain entry
        let entry = JournalEntry::create(idempotency_key, description, lines)
            .map_err(LedgerError::InvalidEntry)?;

        // 4. Persist with balance check (uses its own internal transaction
        //    with SELECT ... FOR UPDATE for serialized balance verification).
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

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Default)]
    struct MockAccountRepository {
        accounts: Mutex<HashMap<AccountId, Account>>,
    }

    #[async_trait]
    impl AccountRepository for MockAccountRepository {
        async fn create(&self, account: &Account) -> Result<(), LedgerRepositoryError> {
            let mut store = self.accounts.lock().unwrap();
            if store.values().any(|a| a.code == account.code) {
                return Err(LedgerRepositoryError::Conflict("code exists".to_string()));
            }
            store.insert(account.id, account.clone());
            Ok(())
        }

        async fn find_by_id(&self, id: AccountId) -> Result<Account, LedgerRepositoryError> {
            let store = self.accounts.lock().unwrap();
            store
                .get(&id)
                .cloned()
                .ok_or(LedgerRepositoryError::NotFound)
        }

        async fn find_by_code(&self, code: &str) -> Result<Account, LedgerRepositoryError> {
            let store = self.accounts.lock().unwrap();
            store
                .values()
                .find(|a| a.code == code)
                .cloned()
                .ok_or(LedgerRepositoryError::NotFound)
        }

        async fn list_all(&self) -> Result<Vec<Account>, LedgerRepositoryError> {
            let store = self.accounts.lock().unwrap();
            Ok(store.values().cloned().collect())
        }
    }

    #[derive(Default)]
    struct MockEntryRepository {
        entries: Mutex<Vec<JournalEntry>>,
        balances: Mutex<HashMap<AccountId, Money>>,
    }

    #[async_trait]
    impl EntryRepository for MockEntryRepository {
        async fn post_entry(&self, entry: &JournalEntry) -> Result<(), LedgerRepositoryError> {
            self.entries.lock().unwrap().push(entry.clone());
            let mut balances = self.balances.lock().unwrap();
            for line in &entry.lines {
                let current = balances
                    .get(&line.account_id)
                    .cloned()
                    .unwrap_or_else(|| Money::new(0));
                let new_bal = match line.direction {
                    EntryDirection::Debit => current
                        .add(line.amount)
                        .map_err(|e| LedgerRepositoryError::InvalidState(e.to_string()))?,
                    EntryDirection::Credit => current
                        .sub(line.amount)
                        .map_err(|e| LedgerRepositoryError::InvalidState(e.to_string()))?,
                };
                balances.insert(line.account_id, new_bal);
            }
            Ok(())
        }

        async fn post_entry_in_tx(
            &self,
            _tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
            entry: &JournalEntry,
        ) -> Result<(), LedgerRepositoryError> {
            // Mock: delegate to non-tx version
            self.post_entry(entry).await
        }

        async fn post_entry_idempotent(
            &self,
            entry: &JournalEntry,
        ) -> Result<Option<JournalEntry>, LedgerRepositoryError> {
            // Check if already exists
            if let Some(existing) = self.find_by_idempotency_key(entry.idempotency_key).await? {
                return Ok(Some(existing));
            }
            // Insert
            self.post_entry(entry).await?;
            Ok(None)
        }

        async fn post_entry_with_balance_check(
            &self,
            entry: &JournalEntry,
            checked_account_id: AccountId,
            min_required_balance: i64,
        ) -> Result<(), LedgerRepositoryError> {
            let current = self.get_account_balance(checked_account_id).await?;
            if current.amount_minor < min_required_balance {
                return Err(LedgerRepositoryError::Conflict(
                    "insufficient balance".to_string(),
                ));
            }
            self.post_entry(entry).await
        }

        async fn find_by_id(
            &self,
            id: crate::domain::entry::EntryId,
        ) -> Result<JournalEntry, LedgerRepositoryError> {
            let store = self.entries.lock().unwrap();
            store
                .iter()
                .find(|e| e.id == id)
                .cloned()
                .ok_or(LedgerRepositoryError::NotFound)
        }

        async fn find_by_idempotency_key(
            &self,
            key: Uuid,
        ) -> Result<Option<JournalEntry>, LedgerRepositoryError> {
            let store = self.entries.lock().unwrap();
            Ok(store.iter().find(|e| e.idempotency_key == key).cloned())
        }

        async fn find_by_idempotency_key_in_tx(
            &self,
            _tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
            key: Uuid,
        ) -> Result<Option<JournalEntry>, LedgerRepositoryError> {
            // Mock: delegate to non-tx version
            self.find_by_idempotency_key(key).await
        }

        async fn get_account_balance(
            &self,
            account_id: AccountId,
        ) -> Result<Money, LedgerRepositoryError> {
            let store = self.balances.lock().unwrap();
            Ok(store
                .get(&account_id)
                .cloned()
                .unwrap_or_else(|| Money::new(0)))
        }
    }

    fn build_service() -> (
        LedgerService,
        Arc<MockAccountRepository>,
        Arc<MockEntryRepository>,
    ) {
        let accounts = Arc::new(MockAccountRepository::default());
        let entries = Arc::new(MockEntryRepository::default());
        let pool = sqlx::PgPool::connect_lazy("postgres://localhost/test").unwrap();
        let service = LedgerService::new(accounts.clone(), entries.clone(), pool);
        (service, accounts, entries)
    }

    #[test]
    fn test_ledger_error_display() {
        assert_eq!(
            format!("{}", LedgerError::AccountNotFound("1000".to_string())),
            "account not found: 1000"
        );
        assert_eq!(
            format!("{}", LedgerError::InvalidEntry("unbalanced".to_string())),
            "invalid entry: unbalanced"
        );
        assert_eq!(
            format!("{}", LedgerError::Conflict("duplicate code".to_string())),
            "conflict: duplicate code"
        );
    }

    #[tokio::test]
    async fn test_create_and_list_accounts() {
        let (service, _, _) = build_service();
        let acc1 = service
            .create_account(
                "1000".to_string(),
                "Cash".to_string(),
                AccountType::Asset,
                "SATS".to_string(),
            )
            .await
            .unwrap();

        let acc2 = service
            .create_account(
                "2000".to_string(),
                "Customer Deposits".to_string(),
                AccountType::Liability,
                "SATS".to_string(),
            )
            .await
            .unwrap();

        let list = service.list_accounts().await.unwrap();
        assert_eq!(list.len(), 2);
        assert!(list.iter().any(|a| a.id == acc1.id));
        assert!(list.iter().any(|a| a.id == acc2.id));
    }

    #[tokio::test]
    async fn test_get_and_create_user_account_isolation() {
        let (service, _, _) = build_service();
        let user_id = Uuid::new_v4();

        // User account doesn't exist yet: returns AccountNotFound (no unsafe fallback to 2000)
        let err = service.get_user_account(user_id).await;
        assert!(matches!(err, Err(LedgerError::AccountNotFound(_))));

        // Create isolated user account 2000-<user_id> via get_or_create_user_account
        let user_acc = service.get_or_create_user_account(user_id).await.unwrap();
        assert_eq!(user_acc.code, format!("2000-{}", user_id));
        assert_eq!(user_acc.account_type, AccountType::Liability);

        // Fetching existing account returns the exact same account
        let found = service.get_user_account(user_id).await.unwrap();
        assert_eq!(found.id, user_acc.id);

        // Legacy USER_<id> accounts are also resolved
        let legacy_user_id = Uuid::new_v4();
        let legacy_acc = service
            .create_account(
                format!("USER_{legacy_user_id}"),
                "Legacy User".to_string(),
                AccountType::Liability,
                "SATS".to_string(),
            )
            .await
            .unwrap();

        let legacy_found = service.get_user_account(legacy_user_id).await.unwrap();
        assert_eq!(legacy_found.id, legacy_acc.id);
    }

    #[tokio::test]
    async fn test_post_transaction_and_idempotency() {
        let (service, _, _) = build_service();
        let cash = service
            .create_account(
                "1000".to_string(),
                "Cash".to_string(),
                AccountType::Asset,
                "SATS".to_string(),
            )
            .await
            .unwrap();
        let equity = service
            .create_account(
                "3000".to_string(),
                "Equity".to_string(),
                AccountType::Equity,
                "SATS".to_string(),
            )
            .await
            .unwrap();

        let idempotency_key = Uuid::new_v4();
        let lines = vec![
            (cash.id, EntryDirection::Debit, Money::new(1000)),
            (equity.id, EntryDirection::Credit, Money::new(1000)),
        ];

        let entry1 = service
            .post_transaction(
                idempotency_key,
                "Initial deposit".to_string(),
                lines.clone(),
            )
            .await
            .unwrap();

        assert_eq!(entry1.idempotency_key, idempotency_key);

        // Replay same idempotency key
        let entry2 = service
            .post_transaction(idempotency_key, "Initial deposit".to_string(), lines)
            .await
            .unwrap();

        assert_eq!(entry1.id, entry2.id);

        let bal = service.get_account_balance(cash.id).await.unwrap();
        assert_eq!(bal.amount_minor, 1000);
    }

    #[tokio::test]
    async fn test_post_transaction_unbalanced_fails() {
        let (service, _, _) = build_service();
        let cash = service
            .create_account(
                "1000".to_string(),
                "Cash".to_string(),
                AccountType::Asset,
                "SATS".to_string(),
            )
            .await
            .unwrap();

        let lines = vec![(cash.id, EntryDirection::Debit, Money::new(1000))];

        let res = service
            .post_transaction(Uuid::new_v4(), "Unbalanced".to_string(), lines)
            .await;

        assert!(matches!(res, Err(LedgerError::InvalidEntry(_))));
    }

    #[tokio::test]
    async fn test_post_transaction_with_balance_check() {
        let (service, _, _) = build_service();
        let cash = service
            .create_account(
                "1000".to_string(),
                "Cash".to_string(),
                AccountType::Asset,
                "SATS".to_string(),
            )
            .await
            .unwrap();
        let equity = service
            .create_account(
                "3000".to_string(),
                "Equity".to_string(),
                AccountType::Equity,
                "SATS".to_string(),
            )
            .await
            .unwrap();

        let lines = vec![
            (cash.id, EntryDirection::Debit, Money::new(1000)),
            (equity.id, EntryDirection::Credit, Money::new(1000)),
        ];

        // Should fail when cash balance (0) is below required 500
        let res = service
            .post_transaction_with_balance_check(
                Uuid::new_v4(),
                "Withdrawal".to_string(),
                lines.clone(),
                cash.id,
                500,
            )
            .await;
        assert!(matches!(res, Err(LedgerError::Repository(_))));
    }
}
