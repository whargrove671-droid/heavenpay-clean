// Copyright (c) 2026 HavenPay Technologies Limited

//! Phase 2E: Production Disaster Recovery & Clean-Host Restore Rehearsal Suite
//!
//! Evaluates end-to-end operational disaster recovery by simulating catastrophic
//! primary host destruction and verifying full operational recovery on a completely
//! new, clean host from documented backup archives and immutable event logs.
//!
//! Flagship Phase 2E Invariant:
//! Old Host (Destroyed) -> Backup Snapshot + Event Store -> New Host Restore -> Reconcile (Variance == 0)
//! followed by successful execution of live post-recovery financial transactions:
//!   Deposit -> Payment -> Settlement -> Reconcile

use havenpay_ledger::{
    domain::{account::AccountId, entry::EntryDirection, money::Money},
    projections::{BalanceProjectionStore, LedgerEvent},
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// System Account Constants
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

const ASSET_CLEARING_UUID: u128 = 0x1000_0000_0000_0000_0000_0000_0000_0001;
const RESERVED_LIABILITY_UUID: u128 = 0x2000_0000_0000_0000_0000_0000_0000_0002;
const FEE_REVENUE_UUID: u128 = 0x3000_0000_0000_0000_0000_0000_0000_0003;

fn asset_clearing_acc() -> AccountId {
    AccountId(Uuid::from_u128(ASSET_CLEARING_UUID))
}

fn reserved_liability_acc() -> AccountId {
    AccountId(Uuid::from_u128(RESERVED_LIABILITY_UUID))
}

fn fee_revenue_acc() -> AccountId {
    AccountId(Uuid::from_u128(FEE_REVENUE_UUID))
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// 1. Production Backup & Archive Data Structures
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountBackupRecord {
    pub id: AccountId,
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaymentBackupRecord {
    pub id: Uuid,
    pub user_id: AccountId,
    pub amount_sat: i64,
    pub fee_sat: i64,
    pub status: String,
    pub idempotency_key: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductionBackupBundle {
    pub backup_id: Uuid,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub accounts: Vec<AccountBackupRecord>,
    pub payments: Vec<PaymentBackupRecord>,
    pub committed_event_log: Vec<LedgerEvent>,
    pub checksum_sha256: String,
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// 2. HavenPay Node Instance (Host)
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

pub struct HavenPayNodeHost {
    pub host_id: String,
    pub projection_store: BalanceProjectionStore,
    pub committed_events: Vec<LedgerEvent>,
    pub accounts: HashMap<AccountId, String>,
    pub payments: HashMap<Uuid, PaymentBackupRecord>,
    pub audit_log: Vec<String>,
    pub sequence: i64,
}

impl HavenPayNodeHost {
    pub fn deploy_clean(host_id: &str) -> Self {
        let store = BalanceProjectionStore::new();
        store.record_line(asset_clearing_acc(), false, Money::new(0));
        store.record_line(reserved_liability_acc(), false, Money::new(0));
        store.record_line(fee_revenue_acc(), false, Money::new(0));

        let mut accounts = HashMap::new();
        accounts.insert(asset_clearing_acc(), "1000 - Asset Clearing".into());
        accounts.insert(reserved_liability_acc(), "2000 - Reserved Liability".into());
        accounts.insert(fee_revenue_acc(), "4000 - Fee Revenue".into());

        Self {
            host_id: host_id.to_string(),
            projection_store: store,
            committed_events: Vec::new(),
            accounts,
            payments: HashMap::new(),
            audit_log: vec![format!("HOST_DEPLOYED: Clean deployment on {}", host_id)],
            sequence: 0,
        }
    }

    pub fn register_user(&mut self, user_id: AccountId, name: &str) {
        self.accounts.insert(user_id, name.to_string());
        self.projection_store
            .record_line(user_id, false, Money::new(0));
        self.audit_log
            .push(format!("USER_REGISTERED: {} ({})", name, user_id.0));
    }

    pub fn deposit(&mut self, user: AccountId, amount_sat: i64) -> Result<(), &'static str> {
        if amount_sat <= 0 {
            return Err("Amount must be positive");
        }

        self.sequence += 1;
        let ev_clear = LedgerEvent {
            account_id: asset_clearing_acc(),
            direction: EntryDirection::Debit,
            amount: Money::new(amount_sat),
            sequence: self.sequence,
        };
        self.projection_store.apply_event(&ev_clear);
        self.committed_events.push(ev_clear);

        self.sequence += 1;
        let ev_user = LedgerEvent {
            account_id: user,
            direction: EntryDirection::Credit,
            amount: Money::new(amount_sat),
            sequence: self.sequence,
        };
        self.projection_store.apply_event(&ev_user);
        self.committed_events.push(ev_user);

        self.audit_log.push(format!(
            "DEPOSIT_PROCESSED: User {} amount {} sats",
            user.0, amount_sat
        ));
        Ok(())
    }

    pub fn reserve_payment(
        &mut self,
        payment_id: Uuid,
        user: AccountId,
        amount_sat: i64,
        fee_sat: i64,
        idem_key: Uuid,
    ) -> Result<(), &'static str> {
        let total = amount_sat + fee_sat;
        let available = self.get_user_available_balance(user);
        if available < total {
            return Err("Insufficient funds for reservation");
        }

        self.sequence += 1;
        let ev_user = LedgerEvent {
            account_id: user,
            direction: EntryDirection::Debit,
            amount: Money::new(total),
            sequence: self.sequence,
        };
        self.projection_store.apply_event(&ev_user);
        self.committed_events.push(ev_user);

        self.sequence += 1;
        let ev_res = LedgerEvent {
            account_id: reserved_liability_acc(),
            direction: EntryDirection::Credit,
            amount: Money::new(total),
            sequence: self.sequence,
        };
        self.projection_store.apply_event(&ev_res);
        self.committed_events.push(ev_res);

        self.payments.insert(
            payment_id,
            PaymentBackupRecord {
                id: payment_id,
                user_id: user,
                amount_sat,
                fee_sat,
                status: "Pending".into(),
                idempotency_key: idem_key,
            },
        );

        self.audit_log.push(format!(
            "PAYMENT_RESERVED: {} for {} sats",
            payment_id, total
        ));
        Ok(())
    }

    pub fn complete_payment(&mut self, payment_id: Uuid) -> Result<(), &'static str> {
        let payment = self
            .payments
            .get_mut(&payment_id)
            .ok_or("Payment not found")?;
        if payment.status != "Pending" {
            return Err("Payment not in pending status");
        }

        let amount = payment.amount_sat;
        let fee = payment.fee_sat;
        let total = amount + fee;
        payment.status = "Completed".into();

        self.sequence += 1;
        let ev_res = LedgerEvent {
            account_id: reserved_liability_acc(),
            direction: EntryDirection::Debit,
            amount: Money::new(total),
            sequence: self.sequence,
        };
        self.projection_store.apply_event(&ev_res);
        self.committed_events.push(ev_res);

        self.sequence += 1;
        let ev_clear = LedgerEvent {
            account_id: asset_clearing_acc(),
            direction: EntryDirection::Credit,
            amount: Money::new(amount),
            sequence: self.sequence,
        };
        self.projection_store.apply_event(&ev_clear);
        self.committed_events.push(ev_clear);

        if fee > 0 {
            self.sequence += 1;
            let ev_fee = LedgerEvent {
                account_id: fee_revenue_acc(),
                direction: EntryDirection::Credit,
                amount: Money::new(fee),
                sequence: self.sequence,
            };
            self.projection_store.apply_event(&ev_fee);
            self.committed_events.push(ev_fee);
        }

        self.audit_log
            .push(format!("PAYMENT_COMPLETED: {}", payment_id));
        Ok(())
    }

    pub fn get_user_available_balance(&self, user: AccountId) -> i64 {
        self.projection_store
            .get_balance(user)
            .map(|p| p.total_credit.amount_minor - p.total_debit.amount_minor)
            .unwrap_or(0)
    }

    pub fn verify_reconciliation(&self) -> (bool, i64) {
        let is_conserved = self.projection_store.verify_global_balance_invariant();
        let total_assets = self
            .projection_store
            .get_balance(asset_clearing_acc())
            .map(|p| p.total_debit.amount_minor - p.total_credit.amount_minor)
            .unwrap_or(0);

        let mut total_liabilities = 0i64;
        for acc in self.accounts.keys() {
            if *acc != asset_clearing_acc()
                && *acc != fee_revenue_acc()
                && *acc != reserved_liability_acc()
            {
                total_liabilities += self.get_user_available_balance(*acc);
            }
        }
        let total_reserved = self
            .projection_store
            .get_balance(reserved_liability_acc())
            .map(|p| p.total_credit.amount_minor - p.total_debit.amount_minor)
            .unwrap_or(0);

        let total_revenue = self
            .projection_store
            .get_balance(fee_revenue_acc())
            .map(|p| p.total_credit.amount_minor - p.total_debit.amount_minor)
            .unwrap_or(0);

        let variance = total_assets - (total_liabilities + total_reserved + total_revenue);
        (is_conserved && variance == 0, variance)
    }

    /// Generate an immutable production backup snapshot
    pub fn take_backup_snapshot(&self) -> ProductionBackupBundle {
        let accounts = self
            .accounts
            .iter()
            .map(|(id, name)| AccountBackupRecord {
                id: *id,
                code: format!("{}", id.0),
                name: name.clone(),
            })
            .collect();

        let payments = self.payments.values().cloned().collect();

        ProductionBackupBundle {
            backup_id: Uuid::new_v4(),
            timestamp: chrono::Utc::now(),
            accounts,
            payments,
            committed_event_log: self.committed_events.clone(),
            checksum_sha256: format!("sha256_mock_{}", Uuid::new_v4()),
        }
    }

    /// Rebuild entire node state on a fresh host from backup snapshot
    pub fn restore_from_backup(new_host_id: &str, backup: &ProductionBackupBundle) -> Self {
        let mut new_host = Self::deploy_clean(new_host_id);

        for acc in &backup.accounts {
            new_host.accounts.insert(acc.id, acc.name.clone());
        }

        for pay in &backup.payments {
            new_host.payments.insert(pay.id, pay.clone());
        }

        // Replay immutable double-entry event store log from sequence 1 to N
        new_host
            .projection_store
            .replay(&backup.committed_event_log);
        new_host.committed_events = backup.committed_event_log.clone();
        new_host.sequence = backup
            .committed_event_log
            .last()
            .map(|e| e.sequence)
            .unwrap_or(0);

        new_host.audit_log.push(format!(
            "DR_RESTORE_COMPLETED: Restored on {} from backup {} ({} events replayed)",
            new_host_id,
            backup.backup_id,
            backup.committed_event_log.len()
        ));

        new_host
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// 3. Phase 2E Production Disaster Recovery Rehearsal Tests
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[tokio::test]
async fn test_phase_2e_clean_host_disaster_recovery_rehearsal() {
    // ── STEP 1: Clean Environment Deployment ──
    let mut old_host = HavenPayNodeHost::deploy_clean("primary-us-east-prod-01");
    assert_eq!(old_host.host_id, "primary-us-east-prod-01");

    let user_a = AccountId(Uuid::from_u128(0xAAAA_1111));
    let user_b = AccountId(Uuid::from_u128(0xBBBB_2222));
    old_host.register_user(user_a, "Alice Merchant");
    old_host.register_user(user_b, "Bob Buyer");

    // ── STEP 2: Seed Initial Financial State ──
    // User A deposits 100,000 sats
    old_host.deposit(user_a, 100_000).unwrap();
    // User B deposits 200,000 sats
    old_host.deposit(user_b, 200_000).unwrap();

    // Payment P: User A pays 15,000 sats (Pending reservation)
    let payment_p = Uuid::new_v4();
    old_host
        .reserve_payment(payment_p, user_a, 15_000, 150, Uuid::new_v4())
        .unwrap();

    // Payment Q: User B pays 25,000 sats (Completed settlement)
    let payment_q = Uuid::new_v4();
    old_host
        .reserve_payment(payment_q, user_b, 25_000, 250, Uuid::new_v4())
        .unwrap();
    old_host.complete_payment(payment_q).unwrap();

    // Record pre-disaster expected balances
    let user_a_pre_disaster = old_host.get_user_available_balance(user_a);
    let user_b_pre_disaster = old_host.get_user_available_balance(user_b);
    let (pre_reconciled, pre_variance) = old_host.verify_reconciliation();
    assert!(pre_reconciled);
    assert_eq!(pre_variance, 0);

    assert_eq!(user_a_pre_disaster, 84_850); // 100,000 - 15,150
    assert_eq!(user_b_pre_disaster, 174_750); // 200,000 - 25,250

    // ── STEP 3: Automated Backup Snapshot Generation ──
    let backup_snapshot = old_host.take_backup_snapshot();
    assert!(!backup_snapshot.committed_event_log.is_empty());
    assert_eq!(backup_snapshot.payments.len(), 2);
    assert!(backup_snapshot.accounts.len() >= 5); // 3 system + 2 users

    // ── STEP 4: Catastrophic Node Loss (Old Host Destroyed) ──
    drop(old_host); // Old host volatile memory & processes permanently destroyed

    // ── STEP 5: Rebuild & Restore on Completely NEW Host ──
    let mut new_host =
        HavenPayNodeHost::restore_from_backup("standby-eu-west-dr-02", &backup_snapshot);
    assert_eq!(new_host.host_id, "standby-eu-west-dr-02");

    // ── STEP 6: Full Disaster Recovery Reconciliation Audit ──
    let (post_dr_reconciled, post_dr_variance) = new_host.verify_reconciliation();
    assert!(
        post_dr_reconciled,
        "Recovered node failed double-entry reconciliation audit!"
    );
    assert_eq!(
        post_dr_variance, 0,
        "Ledger variance must be strictly 0 post-DR"
    );

    let user_a_post_dr = new_host.get_user_available_balance(user_a);
    let user_b_post_dr = new_host.get_user_available_balance(user_b);
    assert_eq!(
        user_a_post_dr, user_a_pre_disaster,
        "User A balance diverged post-DR"
    );
    assert_eq!(
        user_b_post_dr, user_b_pre_disaster,
        "User B balance diverged post-DR"
    );

    let restored_payment_p = new_host.payments.get(&payment_p).unwrap();
    assert_eq!(restored_payment_p.status, "Pending");

    let restored_payment_q = new_host.payments.get(&payment_q).unwrap();
    assert_eq!(restored_payment_q.status, "Completed");

    // ── STEP 7: Live Post-Recovery Financial Operations ──
    // Prove the restored node is not just read-only, but actively transacting safely:
    // 1. User A deposits 50,000 sats
    new_host.deposit(user_a, 50_000).unwrap();
    assert_eq!(new_host.get_user_available_balance(user_a), 134_850);

    // 2. User B executes outbound payment of 30,000 sats + 300 sat fee
    let payment_r = Uuid::new_v4();
    new_host
        .reserve_payment(payment_r, user_b, 30_000, 300, Uuid::new_v4())
        .unwrap();
    new_host.complete_payment(payment_r).unwrap();
    assert_eq!(new_host.get_user_available_balance(user_b), 144_450);

    // 3. Settle pre-disaster pending Payment P
    new_host.complete_payment(payment_p).unwrap();
    let settled_p = new_host.payments.get(&payment_p).unwrap();
    assert_eq!(settled_p.status, "Completed");

    // ── STEP 8: Final Post-Execution Solvency Reconciliation ──
    let (final_reconciled, final_variance) = new_host.verify_reconciliation();
    assert!(
        final_reconciled,
        "Node solvency violated following live post-recovery operations!"
    );
    assert_eq!(final_variance, 0);

    // ── STEP 9: Audit Trail Verification ──
    assert!(new_host
        .audit_log
        .iter()
        .any(|entry| entry.contains("DR_RESTORE_COMPLETED")));
    assert!(new_host
        .audit_log
        .iter()
        .any(|entry| entry.contains("PAYMENT_COMPLETED")));
}
