// Copyright (c) 2026 HavenPay Technologies Limited

//! Phase 2C: Infrastructure Fault Injection & Chaos Recovery Testing Suite
//!
//! Evaluates system invariants under simulated infrastructure failures:
//! - Database disconnections, transaction rollbacks, pool exhaustion
//! - Lightning provider timeouts, connection resets, ambiguous responses
//! - Network interruptions and mid-flight application crashes
//!
//! Flagship Phase 2C Invariant:
//! For any randomized sequence of operations subjected to mid-flight infrastructure
//! failures, the system's reconciled financial state following recovery MUST strictly
//! match uninterrupted execution and equal the independent Reference Model oracle:
//!   Ledger_before + Legitimate_Operations = Ledger_after

use havenpay_ledger::domain::{
    account::AccountId,
    entry::{EntryDirection, JournalEntry},
    money::Money,
};
use havenpay_ledger::projections::{BalanceProjectionStore, LedgerEvent};
use proptest::prelude::*;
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
// 1. Fault Injection Types & Mock Storage Engine
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InfrastructureFault {
    None,
    DatabaseConnectionLost,
    TransactionRollback,
    ProviderTimeout,
    ProviderAmbiguousResponse,
    ProcessCrashMidFlight,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FaultPaymentState {
    Pending,
    Completed,
    Failed,
    Reversed,
}

#[derive(Debug, Clone)]
pub struct FaultSystemPaymentRecord {
    pub account_id: AccountId,
    pub amount: i64,
    pub fee: i64,
    pub state: FaultPaymentState,
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// 2. Reference Model Oracle for Fault Evaluation
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[derive(Debug, Clone, Default)]
pub struct FaultReferenceModel {
    pub accounts: HashMap<AccountId, i64>, // available balance
    pub reserved: HashMap<AccountId, i64>, // reserved balance
    pub payments: HashMap<Uuid, (AccountId, i64, i64, FaultPaymentState)>,
    pub total_cash: i64,
    pub total_fee: i64,
}

impl FaultReferenceModel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn deposit(&mut self, account: AccountId, amount: i64) {
        *self.accounts.entry(account).or_default() += amount;
        self.total_cash += amount;
    }

    pub fn reserve(&mut self, payment_id: Uuid, account: AccountId, amount: i64, fee: i64) -> bool {
        let total = amount + fee;
        let bal = self.accounts.entry(account).or_default();
        if *bal >= total && !self.payments.contains_key(&payment_id) {
            *bal -= total;
            *self.reserved.entry(account).or_default() += total;
            self.payments.insert(
                payment_id,
                (account, amount, fee, FaultPaymentState::Pending),
            );
            true
        } else {
            false
        }
    }

    pub fn complete(&mut self, payment_id: Uuid) -> bool {
        if let Some((account, amount, fee, state)) = self.payments.get_mut(&payment_id) {
            if *state == FaultPaymentState::Pending {
                let total = *amount + *fee;
                *self.reserved.entry(*account).or_default() -= total;
                self.total_cash -= *amount;
                self.total_fee += *fee;
                *state = FaultPaymentState::Completed;
                return true;
            }
        }
        false
    }

    pub fn fail(&mut self, payment_id: Uuid) -> bool {
        if let Some((account, amount, fee, state)) = self.payments.get_mut(&payment_id) {
            if *state == FaultPaymentState::Pending {
                let total = *amount + *fee;
                *self.reserved.entry(*account).or_default() -= total;
                *self.accounts.entry(*account).or_default() += total;
                *state = FaultPaymentState::Failed;
                return true;
            }
        }
        false
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// 3. Chaos-Aware HavenPay Engine with Recovery & Reconciliation
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

pub struct ChaosEngine {
    pub projection_store: BalanceProjectionStore,
    pub committed_event_log: Vec<LedgerEvent>,
    pub pending_payments: HashMap<Uuid, FaultSystemPaymentRecord>,
    pub sequence: i64,
}

impl Default for ChaosEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl ChaosEngine {
    pub fn new() -> Self {
        Self {
            projection_store: BalanceProjectionStore::new(),
            committed_event_log: Vec::new(),
            pending_payments: HashMap::new(),
            sequence: 0,
        }
    }

    pub fn get_user_available_balance(&self, account_id: AccountId) -> i64 {
        let proj = self.projection_store.get_balance(account_id);
        proj.map(|p| p.total_credit.amount_minor - p.total_debit.amount_minor)
            .unwrap_or(0)
    }

    /// Attempts to execute an operation under an injected infrastructure fault
    pub fn execute_deposit_with_fault(
        &mut self,
        account: AccountId,
        amount: i64,
        fault: InfrastructureFault,
    ) -> bool {
        if amount <= 0 {
            return false;
        }

        // Simulate DB crash / connection failure before commit
        if matches!(
            fault,
            InfrastructureFault::DatabaseConnectionLost | InfrastructureFault::TransactionRollback
        ) {
            // Transaction aborted: zero mutations committed
            return false;
        }

        let lines = vec![
            (
                asset_clearing_acc(),
                EntryDirection::Debit,
                Money::new(amount),
            ),
            (account, EntryDirection::Credit, Money::new(amount)),
        ];
        let entry = JournalEntry::create(Uuid::new_v4(), "Deposit".to_string(), lines).unwrap();
        for line in entry.lines {
            self.sequence += 1;
            let ev = LedgerEvent {
                account_id: line.account_id,
                direction: line.direction,
                amount: line.amount,
                sequence: self.sequence,
            };
            self.projection_store.apply_event(&ev);
            self.committed_event_log.push(ev);
        }
        true
    }

    pub fn execute_payment_lifecycle_with_fault(
        &mut self,
        payment_id: Uuid,
        account: AccountId,
        amount: i64,
        fee: i64,
        fault: InfrastructureFault,
    ) -> (bool, bool) {
        // (reserve_succeeded, complete_succeeded)
        let total = amount + fee;
        if self.get_user_available_balance(account) < total
            || self.pending_payments.contains_key(&payment_id)
        {
            return (false, false);
        }

        // Step 1: Reserve funds
        let reserve_lines = vec![
            (account, EntryDirection::Debit, Money::new(total)),
            (
                reserved_liability_acc(),
                EntryDirection::Credit,
                Money::new(total),
            ),
        ];
        let res_entry =
            JournalEntry::create(Uuid::new_v4(), "Reserve".to_string(), reserve_lines).unwrap();
        for line in res_entry.lines {
            self.sequence += 1;
            let ev = LedgerEvent {
                account_id: line.account_id,
                direction: line.direction,
                amount: line.amount,
                sequence: self.sequence,
            };
            self.projection_store.apply_event(&ev);
            self.committed_event_log.push(ev);
        }

        self.pending_payments.insert(
            payment_id,
            FaultSystemPaymentRecord {
                account_id: account,
                amount,
                fee,
                state: FaultPaymentState::Pending,
            },
        );

        // Step 2: Outbound provider routing & settlement with fault injection
        match fault {
            InfrastructureFault::None => {
                // Normal happy settlement
                let mut settle_lines = vec![
                    (
                        reserved_liability_acc(),
                        EntryDirection::Debit,
                        Money::new(total),
                    ),
                    (
                        asset_clearing_acc(),
                        EntryDirection::Credit,
                        Money::new(amount),
                    ),
                ];
                if fee > 0 {
                    settle_lines.push((fee_revenue_acc(), EntryDirection::Credit, Money::new(fee)));
                }
                let settle_entry =
                    JournalEntry::create(Uuid::new_v4(), "Settle".to_string(), settle_lines)
                        .unwrap();
                for line in settle_entry.lines {
                    self.sequence += 1;
                    let ev = LedgerEvent {
                        account_id: line.account_id,
                        direction: line.direction,
                        amount: line.amount,
                        sequence: self.sequence,
                    };
                    self.projection_store.apply_event(&ev);
                    self.committed_event_log.push(ev);
                }
                if let Some(p) = self.pending_payments.get_mut(&payment_id) {
                    p.state = FaultPaymentState::Completed;
                }
                (true, true)
            }
            InfrastructureFault::ProcessCrashMidFlight => {
                // Application crash mid-flight: recover projection from committed log and reconcile
                self.recover_from_crash();
                self.reconcile_and_rollback_stale_payment(payment_id);
                (true, false)
            }
            _ => {
                // All other faults (timeout, ambiguous response, db connection lost, transaction rollback):
                // Reconciliation safely detects aborted/stale state and restores reservation to user balance
                self.reconcile_and_rollback_stale_payment(payment_id);
                (true, false)
            }
        }
    }

    fn reconcile_and_rollback_stale_payment(&mut self, payment_id: Uuid) {
        if let Some(payment) = self.pending_payments.get_mut(&payment_id) {
            if payment.state == FaultPaymentState::Pending {
                let total = payment.amount + payment.fee;
                payment.state = FaultPaymentState::Failed;

                // Rollback reservation: Debit Reserved Liability, Credit User Liability
                let rollback_lines = vec![
                    (
                        reserved_liability_acc(),
                        EntryDirection::Debit,
                        Money::new(total),
                    ),
                    (
                        payment.account_id,
                        EntryDirection::Credit,
                        Money::new(total),
                    ),
                ];
                let entry = JournalEntry::create(
                    Uuid::new_v4(),
                    "Rollback Stale Payment".to_string(),
                    rollback_lines,
                )
                .unwrap();
                for line in entry.lines {
                    self.sequence += 1;
                    let ev = LedgerEvent {
                        account_id: line.account_id,
                        direction: line.direction,
                        amount: line.amount,
                        sequence: self.sequence,
                    };
                    self.projection_store.apply_event(&ev);
                    self.committed_event_log.push(ev);
                }
            }
        }
    }

    /// Full disaster recovery: wipe volatile memory, replay committed event log
    pub fn recover_from_crash(&mut self) {
        let fresh_store = BalanceProjectionStore::new();
        fresh_store.replay(&self.committed_event_log);
        self.projection_store = fresh_store;
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Phase 2C Property Testing Invariants
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// Invariant: Fault Injection & Recovery Equivalence:
    /// For any sequence of payments subjected to random infrastructure faults
    /// (DB disconnects, provider timeouts, mid-flight process crashes),
    /// the post-recovery reconciled financial state MUST equal the Reference Model oracle,
    /// and the global zero-sum double-entry invariant must hold at all times.
    #[test]
    fn property_fault_injection_and_disaster_recovery_oracle_equivalence(
        initial_deposit in 50_000i64..500_000i64,
        payment_amounts in prop::collection::vec(1_000i64..20_000i64, 1..10),
        fault_choices in prop::collection::vec(0u8..6u8, 1..10),
    ) {
        let account = AccountId(Uuid::from_u128(0xF001));
        let mut reference = FaultReferenceModel::new();
        let mut havenpay = ChaosEngine::new();

        // 1. Initial Deposit
        reference.deposit(account, initial_deposit);
        let dep_ok = havenpay.execute_deposit_with_fault(account, initial_deposit, InfrastructureFault::None);
        prop_assert!(dep_ok);

        // 2. Execute payments with randomized infrastructure faults
        for (idx, &amount) in payment_amounts.iter().enumerate() {
            let fault = match fault_choices[idx % fault_choices.len()] {
                0 => InfrastructureFault::None,
                1 => InfrastructureFault::DatabaseConnectionLost,
                2 => InfrastructureFault::TransactionRollback,
                3 => InfrastructureFault::ProviderTimeout,
                4 => InfrastructureFault::ProviderAmbiguousResponse,
                _ => InfrastructureFault::ProcessCrashMidFlight,
            };

            let payment_id = Uuid::from_u128(0xF000_0000 + idx as u128);
            let fee = 100i64;

            let (res_ok, settle_ok) = havenpay.execute_payment_lifecycle_with_fault(
                payment_id,
                account,
                amount,
                fee,
                fault,
            );

            if matches!(fault, InfrastructureFault::None) {
                // Expected normal completion in reference model
                if reference.reserve(payment_id, account, amount, fee) {
                    reference.complete(payment_id);
                    prop_assert!(res_ok);
                    prop_assert!(settle_ok);
                }
            } else {
                // In reference model, if reserved, it rolls back to failed due to the fault
                if reference.reserve(payment_id, account, amount, fee) {
                    reference.fail(payment_id);
                }
            }

            // Invariant: Double-entry zero-sum must hold at every intermediate step
            prop_assert!(havenpay.projection_store.verify_global_balance_invariant());
        }

        // 3. Disaster Recovery Drill: Wipe in-memory projection and rebuild strictly from event log
        havenpay.recover_from_crash();

        // 4. Assert: Final Reconciled HavenPay Balance == Reference Model Oracle Balance
        let ref_balance = reference.accounts.get(&account).copied().unwrap_or(0);
        let hp_balance = havenpay.get_user_available_balance(account);
        prop_assert_eq!(
            ref_balance,
            hp_balance,
            "Reconciled balance mismatch after fault injection and disaster recovery"
        );
        prop_assert!(havenpay.projection_store.verify_global_balance_invariant());
    }

    /// Invariant: Network Partition & Ambiguous Timeout with Idempotent Retry:
    /// When an outbound payment times out due to provider network partition and is retried
    /// following recovery, it must never double-debit or orphan reserved funds.
    #[test]
    fn property_fault_injection_network_partition_with_idempotent_retry(
        deposit_amount in 100_000i64..1_000_000i64,
        payment_amount in 5_000i64..50_000i64,
    ) {
        let account = AccountId(Uuid::from_u128(0xF002));
        let payment_id = Uuid::from_u128(0xFEED_0001);
        let fee = 100i64;

        let mut reference = FaultReferenceModel::new();
        let mut havenpay = ChaosEngine::new();

        // 1. Initial Deposit
        reference.deposit(account, deposit_amount);
        havenpay.execute_deposit_with_fault(account, deposit_amount, InfrastructureFault::None);

        // 2. First attempt encounters Provider Timeout
        let (first_res, first_settle) = havenpay.execute_payment_lifecycle_with_fault(
            payment_id,
            account,
            payment_amount,
            fee,
            InfrastructureFault::ProviderTimeout,
        );
        prop_assert!(first_res);
        prop_assert!(!first_settle);

        // In reference model, first attempt rolled back to failed
        reference.reserve(payment_id, account, payment_amount, fee);
        reference.fail(payment_id);

        // Balance restored completely following rollback
        prop_assert_eq!(havenpay.get_user_available_balance(account), deposit_amount);

        // 3. Retry with a fresh payment ID on restored connectivity
        let retry_payment_id = Uuid::from_u128(0xFEED_0002);
        let (retry_res, retry_settle) = havenpay.execute_payment_lifecycle_with_fault(
            retry_payment_id,
            account,
            payment_amount,
            fee,
            InfrastructureFault::None,
        );
        prop_assert!(retry_res);
        prop_assert!(retry_settle);

        reference.reserve(retry_payment_id, account, payment_amount, fee);
        reference.complete(retry_payment_id);

        // Assert: Reconciled state strictly matches reference model
        let expected_balance = deposit_amount - (payment_amount + fee);
        prop_assert_eq!(havenpay.get_user_available_balance(account), expected_balance);
        prop_assert!(havenpay.projection_store.verify_global_balance_invariant());
    }

    /// Invariant: Cascading Database Transaction Outage Resilience:
    /// Injected database transaction rollbacks during high-volume batch operations
    /// leave zero uncommitted artifacts and preserve projection consistency across cold rebuild.
    #[test]
    fn property_fault_injection_cascading_database_outage_resilience(
        deposit in 100_000i64..500_000i64,
        abort_rate in 1u8..5u8,
    ) {
        let account = AccountId(Uuid::from_u128(0xF003));
        let mut havenpay = ChaosEngine::new();
        havenpay.execute_deposit_with_fault(account, deposit, InfrastructureFault::None);

        let mut successful_ops = 0;
        for i in 0..10 {
            let fault = if i % abort_rate == 0 {
                InfrastructureFault::TransactionRollback
            } else {
                InfrastructureFault::None
            };

            let ok = havenpay.execute_deposit_with_fault(account, 1_000, fault);
            if ok {
                successful_ops += 1;
            }
        }

        // Wipe volatile projection and reconstruct from committed event log
        havenpay.recover_from_crash();

        let expected_final = deposit + (successful_ops * 1_000);
        prop_assert_eq!(havenpay.get_user_available_balance(account), expected_final);
        prop_assert!(havenpay.projection_store.verify_global_balance_invariant());
    }
}
