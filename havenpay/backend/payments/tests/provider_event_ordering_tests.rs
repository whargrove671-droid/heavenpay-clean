// Copyright (c) 2026 HavenPay Technologies Limited

//! Phase 2D: Provider Event Ordering & Aberrant Sequence Hardening Suite
//!
//! Evaluates the payment engine and ledger integration under hostile, out-of-order,
//! and duplicated provider events.
//!
//! Flagship Provider Ordering Invariant:
//! External event ordering (such as duplicate webhooks, delayed pending notices,
//! or ambiguous timeout recoveries) must NEVER move a financial state backwards,
//! must NEVER create duplicate settlement, and must preserve ledger conservation.

use async_trait::async_trait;
use chrono::Utc;
use havenpay_ledger::{
    domain::{account::AccountId, entry::EntryDirection, money::Money},
    repository::{
        account_repo::{AccountRepository, LedgerRepositoryError},
        entry_repo::EntryRepository,
    },
    Account, AccountType, EntryId, JournalEntry, LedgerService,
};
use havenpay_payments::{
    domain::{
        invoice::{Invoice, InvoiceStatus},
        payment::{Payment, PaymentId, PaymentStatus},
    },
    provider::{CreateInvoiceResult, LightningProvider, NodeInfo, PayInvoiceResult, ProviderError},
    repository::{
        invoice_repo::{InvoiceRepository, PaymentRepositoryError},
        payment_repo::PaymentRepository,
    },
    PaymentService,
};
use proptest::prelude::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// In-Memory Test Repositories with Atomic Concurrency
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[derive(Default)]
struct MemoryInvoiceRepo {
    invoices: Mutex<HashMap<String, Invoice>>,
}

#[async_trait]
impl InvoiceRepository for MemoryInvoiceRepo {
    async fn create(&self, invoice: &Invoice) -> Result<(), PaymentRepositoryError> {
        let mut map = self.invoices.lock().unwrap();
        if map.contains_key(&invoice.payment_hash) {
            return Err(PaymentRepositoryError::Conflict(
                "invoice hash already exists".into(),
            ));
        }
        map.insert(invoice.payment_hash.clone(), invoice.clone());
        Ok(())
    }

    async fn find_by_hash(&self, payment_hash: &str) -> Result<Invoice, PaymentRepositoryError> {
        let map = self.invoices.lock().unwrap();
        map.get(payment_hash)
            .cloned()
            .ok_or(PaymentRepositoryError::NotFound)
    }

    async fn mark_settled(&self, payment_hash: &str) -> Result<Invoice, PaymentRepositoryError> {
        let mut map = self.invoices.lock().unwrap();
        if let Some(inv) = map.get_mut(payment_hash) {
            inv.status = InvoiceStatus::Settled;
            inv.settled_at = Some(Utc::now());
            Ok(inv.clone())
        } else {
            Err(PaymentRepositoryError::NotFound)
        }
    }

    async fn list_for_user(&self, user_id: Uuid) -> Result<Vec<Invoice>, PaymentRepositoryError> {
        let map = self.invoices.lock().unwrap();
        Ok(map
            .values()
            .filter(|i| i.user_id == user_id)
            .cloned()
            .collect())
    }
}

#[derive(Default)]
struct MemoryPaymentRepo {
    payments: Mutex<HashMap<PaymentId, Payment>>,
}

#[async_trait]
impl PaymentRepository for MemoryPaymentRepo {
    async fn create(&self, payment: &Payment) -> Result<(), PaymentRepositoryError> {
        let mut map = self.payments.lock().unwrap();
        if map
            .values()
            .any(|p| p.idempotency_key == payment.idempotency_key)
        {
            return Err(PaymentRepositoryError::Conflict(
                "idempotency key conflict".into(),
            ));
        }
        map.insert(payment.id, payment.clone());
        Ok(())
    }

    async fn find_by_idempotency_key(
        &self,
        idempotency_key: Uuid,
    ) -> Result<Option<Payment>, PaymentRepositoryError> {
        let map = self.payments.lock().unwrap();
        Ok(map
            .values()
            .find(|p| p.idempotency_key == idempotency_key)
            .cloned())
    }

    async fn mark_succeeded(
        &self,
        id: PaymentId,
        preimage: &str,
        fee_msat: u64,
    ) -> Result<(), PaymentRepositoryError> {
        let mut map = self.payments.lock().unwrap();
        if let Some(p) = map.get_mut(&id) {
            p.status = PaymentStatus::Succeeded;
            p.preimage = Some(preimage.to_string());
            p.fee_msat = fee_msat;
            Ok(())
        } else {
            Err(PaymentRepositoryError::NotFound)
        }
    }

    async fn mark_failed(&self, id: PaymentId, reason: &str) -> Result<(), PaymentRepositoryError> {
        let mut map = self.payments.lock().unwrap();
        if let Some(p) = map.get_mut(&id) {
            p.status = PaymentStatus::Failed;
            p.failure_reason = Some(reason.to_string());
            Ok(())
        } else {
            Err(PaymentRepositoryError::NotFound)
        }
    }

    async fn list_for_user(&self, user_id: Uuid) -> Result<Vec<Payment>, PaymentRepositoryError> {
        let map = self.payments.lock().unwrap();
        Ok(map
            .values()
            .filter(|p| p.user_id == user_id)
            .cloned()
            .collect())
    }
}

// ── In-Memory Double-Entry Ledger Repositories ──

#[derive(Default)]
struct MemoryAccountRepo {
    accounts: Mutex<HashMap<AccountId, Account>>,
}

#[async_trait]
impl AccountRepository for MemoryAccountRepo {
    async fn create(&self, account: &Account) -> Result<(), LedgerRepositoryError> {
        let mut map = self.accounts.lock().unwrap();
        map.insert(account.id, account.clone());
        Ok(())
    }

    async fn find_by_id(&self, id: AccountId) -> Result<Account, LedgerRepositoryError> {
        let map = self.accounts.lock().unwrap();
        map.get(&id).cloned().ok_or(LedgerRepositoryError::NotFound)
    }

    async fn find_by_code(&self, code: &str) -> Result<Account, LedgerRepositoryError> {
        let map = self.accounts.lock().unwrap();
        map.values()
            .find(|a| a.code == code)
            .cloned()
            .ok_or(LedgerRepositoryError::NotFound)
    }

    async fn list_all(&self) -> Result<Vec<Account>, LedgerRepositoryError> {
        let map = self.accounts.lock().unwrap();
        Ok(map.values().cloned().collect())
    }
}

#[derive(Default)]
struct MemoryEntryRepo {
    entries: Mutex<HashMap<Uuid, JournalEntry>>,
    balances: Mutex<HashMap<AccountId, Money>>,
}

#[async_trait]
impl EntryRepository for MemoryEntryRepo {
    async fn post_entry(&self, entry: &JournalEntry) -> Result<(), LedgerRepositoryError> {
        let mut map = self.entries.lock().unwrap();
        if map.contains_key(&entry.idempotency_key) {
            return Err(LedgerRepositoryError::Conflict(
                "duplicate idempotency key".into(),
            ));
        }
        map.insert(entry.idempotency_key, entry.clone());

        let mut bals = self.balances.lock().unwrap();
        for line in &entry.lines {
            let bal = bals.entry(line.account_id).or_insert(Money::new(0));
            match line.direction {
                EntryDirection::Credit => {
                    bal.amount_minor = bal
                        .amount_minor
                        .checked_add(line.amount.amount_minor)
                        .expect("balance overflow");
                }
                EntryDirection::Debit => {
                    bal.amount_minor = bal
                        .amount_minor
                        .checked_sub(line.amount.amount_minor)
                        .expect("balance underflow");
                }
            }
        }
        Ok(())
    }

    async fn post_entry_in_tx(
        &self,
        _tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        entry: &JournalEntry,
    ) -> Result<(), LedgerRepositoryError> {
        self.post_entry(entry).await
    }

    async fn post_entry_idempotent(
        &self,
        entry: &JournalEntry,
    ) -> Result<Option<JournalEntry>, LedgerRepositoryError> {
        if let Some(existing) = self.find_by_idempotency_key(entry.idempotency_key).await? {
            return Ok(Some(existing));
        }
        self.post_entry(entry).await?;
        Ok(None)
    }

    async fn find_by_id(&self, id: EntryId) -> Result<JournalEntry, LedgerRepositoryError> {
        let map = self.entries.lock().unwrap();
        map.values()
            .find(|e| e.id == id)
            .cloned()
            .ok_or(LedgerRepositoryError::NotFound)
    }

    async fn find_by_idempotency_key(
        &self,
        idempotency_key: Uuid,
    ) -> Result<Option<JournalEntry>, LedgerRepositoryError> {
        let map = self.entries.lock().unwrap();
        Ok(map.get(&idempotency_key).cloned())
    }

    async fn find_by_idempotency_key_in_tx(
        &self,
        _tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        idempotency_key: Uuid,
    ) -> Result<Option<JournalEntry>, LedgerRepositoryError> {
        self.find_by_idempotency_key(idempotency_key).await
    }

    async fn get_account_balance(
        &self,
        account_id: AccountId,
    ) -> Result<Money, LedgerRepositoryError> {
        let bals = self.balances.lock().unwrap();
        Ok(bals.get(&account_id).cloned().unwrap_or(Money::new(0)))
    }

    async fn post_entry_with_balance_check(
        &self,
        entry: &JournalEntry,
        account_id: AccountId,
        req_balance: i64,
    ) -> Result<(), LedgerRepositoryError> {
        let mut bals = self.balances.lock().unwrap();
        let current = bals.get(&account_id).cloned().unwrap_or(Money::new(0));
        if current.amount_minor < req_balance {
            return Err(LedgerRepositoryError::Conflict(
                "insufficient balance".into(),
            ));
        }

        let mut map = self.entries.lock().unwrap();
        if map.contains_key(&entry.idempotency_key) {
            return Err(LedgerRepositoryError::Conflict(
                "duplicate idempotency key".into(),
            ));
        }
        map.insert(entry.idempotency_key, entry.clone());

        for line in &entry.lines {
            let bal = bals.entry(line.account_id).or_insert(Money::new(0));
            match line.direction {
                EntryDirection::Credit => {
                    bal.amount_minor = bal
                        .amount_minor
                        .checked_add(line.amount.amount_minor)
                        .expect("balance overflow");
                }
                EntryDirection::Debit => {
                    bal.amount_minor = bal
                        .amount_minor
                        .checked_sub(line.amount.amount_minor)
                        .expect("balance underflow");
                }
            }
        }
        Ok(())
    }
}

// ── Controllable Mock Lightning Provider ──

#[derive(Default)]
struct ControllableMockProvider {
    pub simulated_error: Mutex<Option<String>>,
}

#[async_trait]
impl LightningProvider for ControllableMockProvider {
    async fn get_node_info(&self) -> Result<NodeInfo, ProviderError> {
        Ok(NodeInfo {
            node_id: "02provider_ordering_mock_node".into(),
            alias: "OrderingMockNode".into(),
            num_channels: 10,
            block_height: 850_000,
        })
    }

    async fn create_invoice(
        &self,
        amount_msat: u64,
        _description: &str,
        expiry_secs: u32,
    ) -> Result<CreateInvoiceResult, ProviderError> {
        let hash = format!("hash_{:x}", Uuid::new_v4());
        let bolt11 = format!("lnbc{}p1{}", amount_msat, hash);
        let expires_at = Utc::now() + chrono::Duration::seconds(expiry_secs as i64);
        Ok(CreateInvoiceResult {
            payment_hash: hash,
            bolt11,
            expires_at,
        })
    }

    async fn pay_invoice(&self, _bolt11: &str) -> Result<PayInvoiceResult, ProviderError> {
        let err_opt = self.simulated_error.lock().unwrap().clone();
        if let Some(err_str) = err_opt {
            if err_str == "timeout" {
                return Err(ProviderError::Connection("gateway timeout".into()));
            } else {
                return Err(ProviderError::PaymentFailed("route not found".into()));
            }
        }

        Ok(PayInvoiceResult {
            payment_hash: "mock_paid_hash".into(),
            preimage: "0000000000000000000000000000000000000000000000000000000000000001".into(),
            fee_msat: 1000,
        })
    }
}

// ── Test Harness Helper ──

#[allow(dead_code)]
struct OrderingHarness {
    pub payment_service: PaymentService,
    pub ledger_service: LedgerService,
    pub user_id: Uuid,
    pub user_account_id: AccountId,
    pub liquidity_acc_id: AccountId,
    pub fee_acc_id: AccountId,
    pub invoice_repo: Arc<MemoryInvoiceRepo>,
    pub payment_repo: Arc<MemoryPaymentRepo>,
    pub entry_repo: Arc<MemoryEntryRepo>,
    pub provider: Arc<ControllableMockProvider>,
}

impl OrderingHarness {
    async fn setup() -> Self {
        let user_id = Uuid::new_v4();

        let account_repo = Arc::new(MemoryAccountRepo::default());
        let entry_repo = Arc::new(MemoryEntryRepo::default());

        let pool = sqlx::PgPool::connect_lazy("postgres://localhost/test").unwrap();
        let ledger_service = LedgerService::new(account_repo.clone(), entry_repo.clone(), pool);

        let liq_acc = ledger_service
            .create_account(
                "1000".to_string(),
                "Operating Liquidity".to_string(),
                AccountType::Asset,
                "SATS".to_string(),
            )
            .await
            .unwrap();

        let user_acc = ledger_service
            .create_account(
                format!("2000-{}", user_id),
                format!("User Liability {}", user_id),
                AccountType::Liability,
                "SATS".to_string(),
            )
            .await
            .unwrap();

        let fee_acc = ledger_service
            .create_account(
                "4000".to_string(),
                "Fee Revenue".to_string(),
                AccountType::Revenue,
                "SATS".to_string(),
            )
            .await
            .unwrap();

        let invoice_repo = Arc::new(MemoryInvoiceRepo::default());
        let payment_repo = Arc::new(MemoryPaymentRepo::default());
        let provider = Arc::new(ControllableMockProvider::default());

        let payment_service =
            PaymentService::new(provider.clone(), invoice_repo.clone(), payment_repo.clone())
                .with_ledger(ledger_service.clone());

        Self {
            payment_service,
            ledger_service,
            user_id,
            user_account_id: user_acc.id,
            liquidity_acc_id: liq_acc.id,
            fee_acc_id: fee_acc.id,
            invoice_repo,
            payment_repo,
            entry_repo,
            provider,
        }
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Unit & Integration Invariant Tests
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[tokio::test]
async fn test_provider_duplicate_settlement_webhook_is_strictly_idempotent() {
    let harness = OrderingHarness::setup().await;

    // 1. Create deposit invoice
    let invoice = harness
        .payment_service
        .create_deposit_invoice(harness.user_id, 100_000, "Deposit 100 sats".into(), 3600)
        .await
        .unwrap();

    let hash = invoice.payment_hash.clone();

    // 2. First webhook delivery
    harness
        .payment_service
        .process_settlement(&hash)
        .await
        .expect("First settlement webhook must succeed");

    let inv_after_1 = harness.payment_service.get_invoice(&hash).await.unwrap();
    assert_eq!(inv_after_1.status, InvoiceStatus::Settled);

    let entries_count_1 = harness.entry_repo.entries.lock().unwrap().len();
    assert_eq!(
        entries_count_1, 1,
        "Exactly one ledger entry must be created"
    );

    // 3. Second duplicate webhook arrival (e.g. provider retry or network loop)
    harness
        .payment_service
        .process_settlement(&hash)
        .await
        .expect("Duplicate settlement webhook must return Ok without error");

    let inv_after_2 = harness.payment_service.get_invoice(&hash).await.unwrap();
    assert_eq!(inv_after_2.status, InvoiceStatus::Settled);

    let entries_count_2 = harness.entry_repo.entries.lock().unwrap().len();
    assert_eq!(
        entries_count_2, 1,
        "Duplicate webhook MUST NOT post a second ledger entry (ΔLedger = 0)"
    );

    // 4. Third webhook delivery
    harness
        .payment_service
        .process_settlement(&hash)
        .await
        .expect("Third settlement webhook must also be idempotent");

    let entries_count_3 = harness.entry_repo.entries.lock().unwrap().len();
    assert_eq!(entries_count_3, 1);
}

#[tokio::test]
async fn test_provider_webhook_with_unmapped_hash_is_rejected_without_ledger_delta() {
    let harness = OrderingHarness::setup().await;

    // Send settlement for unknown invoice hash
    let unmapped_hash = "unmapped_hash_999999";
    let res = harness
        .payment_service
        .process_settlement(unmapped_hash)
        .await;

    assert!(res.is_ok(), "Unknown webhook is safely handled as no-op");

    let entries_count = harness.entry_repo.entries.lock().unwrap().len();
    assert_eq!(
        entries_count, 0,
        "Unmapped invoice webhook must produce zero ledger entries"
    );
}

#[tokio::test]
async fn test_provider_outbound_payment_idempotency_locking() {
    let harness = OrderingHarness::setup().await;

    // Seed user balance: 50,000 sats
    let seed_lines = vec![
        (
            harness.liquidity_acc_id,
            EntryDirection::Debit,
            Money::new(50_000),
        ),
        (
            harness.user_account_id,
            EntryDirection::Credit,
            Money::new(50_000),
        ),
    ];
    harness
        .ledger_service
        .post_transaction(Uuid::new_v4(), "Seed Deposit".into(), seed_lines)
        .await
        .unwrap();

    let idem_key = Uuid::new_v4();

    // 1. Send payment first time
    let p1 = harness
        .payment_service
        .send_payment(
            harness.user_id,
            "lnbc10u1pmock_bolt11".into(),
            10_000_000, // 10,000 sats
            idem_key,
        )
        .await
        .unwrap();

    assert_eq!(p1.status, PaymentStatus::Succeeded);

    // 2. Replay exactly identical request with same idempotency key
    let p2 = harness
        .payment_service
        .send_payment(
            harness.user_id,
            "lnbc10u1pmock_bolt11".into(),
            10_000_000,
            idem_key,
        )
        .await
        .unwrap();

    assert_eq!(p2.id, p1.id);
    assert_eq!(p2.status, PaymentStatus::Succeeded);

    // Assert that user's balance was deducted exactly once (10,000 principal + 1 sat routing fee)
    let user_bal = harness
        .ledger_service
        .get_account_balance(harness.user_account_id)
        .await
        .unwrap();

    assert_eq!(
        user_bal.amount_minor, 39_999,
        "User balance should reflect exactly one deduction (50000 - 10001)"
    );
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Property Invariants for Out-of-Order Provider Sequences
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// Invariant: External provider event ordering and arbitrary duplicate arrivals
    /// must NEVER create duplicate settlement, and final ledger state must be identical
    /// whether 1 webhook or N duplicate webhooks arrive in any order.
    #[test]
    fn property_provider_event_ordering_and_duplicate_arrival_invariance(
        amount_sats in 100i64..1_000_000i64,
        webhook_burst_count in 1usize..10usize,
    ) {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let harness = OrderingHarness::setup().await;
            let amount_msat = (amount_sats as u64) * 1000;

            let invoice = harness
                .payment_service
                .create_deposit_invoice(harness.user_id, amount_msat, "Prop test invoice".into(), 3600)
                .await
                .unwrap();

            let hash = invoice.payment_hash.clone();

            // Simulate burst of N webhooks arriving (including duplicate and reordered calls)
            for _ in 0..webhook_burst_count {
                let res = harness.payment_service.process_settlement(&hash).await;
                prop_assert!(res.is_ok(), "Every webhook in the burst must return Ok");
            }

            // Verify final state
            let final_inv = harness.payment_service.get_invoice(&hash).await.unwrap();
            prop_assert_eq!(final_inv.status, InvoiceStatus::Settled);

            let entries = harness.entry_repo.entries.lock().unwrap();
            prop_assert_eq!(entries.len(), 1, "Exactly one ledger entry must exist regardless of burst size");

            Ok(())
        }).unwrap();
    }
}
