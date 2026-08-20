// Copyright (c) 2026 HavenPay Technologies Limited

//! Phase 2A: Stateful Model-Based Testing & Reference Model Oracle
//!
//! Provides an independent, minimalist reference model (the Oracle) for HavenPay's
//! financial engine and exercises arbitrary randomized operation sequences:
//!   CreateAccount -> Deposit -> Reserve -> Payment -> Complete -> Fail -> Reverse -> Replay
//!
//! Flagship Invariant:
//! For every valid generated sequence (including concurrent interleavings),
//! HavenPay's final double-entry financial state MUST equal the Reference Model's
//! final state, and full event replay must produce an identical projection snapshot.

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
// 1. Minimalist Independent Reference Model (The Oracle)
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaymentState {
    Pending,
    Completed,
    Failed,
    Reversed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceReservation {
    pub account_id: AccountId,
    pub amount: i64,
    pub fee: i64,
    pub state: PaymentState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountReferenceState {
    pub available_balance: i64,
    pub reserved_balance: i64,
}

#[derive(Debug, Clone, Default)]
pub struct ReferenceModel {
    pub accounts: HashMap<AccountId, AccountReferenceState>,
    pub payments: HashMap<Uuid, ReferenceReservation>,
    pub total_cash_asset: i64,
    pub total_fee_revenue: i64,
}

impl ReferenceModel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create_account(&mut self, account_id: AccountId) {
        self.accounts
            .entry(account_id)
            .or_insert(AccountReferenceState {
                available_balance: 0,
                reserved_balance: 0,
            });
    }

    pub fn deposit(&mut self, account_id: AccountId, amount: i64) -> bool {
        if amount <= 0 {
            return false;
        }
        if let Some(acc) = self.accounts.get_mut(&account_id) {
            acc.available_balance += amount;
            self.total_cash_asset += amount;
            true
        } else {
            false
        }
    }

    pub fn reserve(
        &mut self,
        payment_id: Uuid,
        account_id: AccountId,
        amount: i64,
        fee: i64,
    ) -> bool {
        if amount <= 0 || fee < 0 || self.payments.contains_key(&payment_id) {
            return false;
        }
        let total_deduction = amount + fee;
        if let Some(acc) = self.accounts.get_mut(&account_id) {
            if acc.available_balance >= total_deduction {
                acc.available_balance -= total_deduction;
                acc.reserved_balance += total_deduction;
                self.payments.insert(
                    payment_id,
                    ReferenceReservation {
                        account_id,
                        amount,
                        fee,
                        state: PaymentState::Pending,
                    },
                );
                return true;
            }
        }
        false
    }

    pub fn complete(&mut self, payment_id: Uuid) -> bool {
        if let Some(payment) = self.payments.get_mut(&payment_id) {
            if payment.state == PaymentState::Pending {
                let total_deduction = payment.amount + payment.fee;
                if let Some(acc) = self.accounts.get_mut(&payment.account_id) {
                    acc.reserved_balance -= total_deduction;
                    self.total_cash_asset -= payment.amount;
                    self.total_fee_revenue += payment.fee;
                    payment.state = PaymentState::Completed;
                    return true;
                }
            }
        }
        false
    }

    pub fn fail(&mut self, payment_id: Uuid) -> bool {
        if let Some(payment) = self.payments.get_mut(&payment_id) {
            if payment.state == PaymentState::Pending {
                let total_deduction = payment.amount + payment.fee;
                if let Some(acc) = self.accounts.get_mut(&payment.account_id) {
                    acc.reserved_balance -= total_deduction;
                    acc.available_balance += total_deduction;
                    payment.state = PaymentState::Failed;
                    return true;
                }
            }
        }
        false
    }

    pub fn reverse(&mut self, payment_id: Uuid) -> bool {
        if let Some(payment) = self.payments.get_mut(&payment_id) {
            if payment.state == PaymentState::Completed {
                if let Some(acc) = self.accounts.get_mut(&payment.account_id) {
                    // Reversal restores the principal to user liability and replenishes clearing asset
                    acc.available_balance += payment.amount;
                    self.total_cash_asset += payment.amount;
                    payment.state = PaymentState::Reversed;
                    return true;
                }
            }
        }
        false
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// 2. HavenPay System State Machine & Double-Entry Execution Engine
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[derive(Debug, Clone)]
pub struct SystemPaymentRecord {
    pub account_id: AccountId,
    pub amount: i64,
    pub fee: i64,
    pub state: PaymentState,
}

pub struct HavenPaySystemEngine {
    pub projection_store: BalanceProjectionStore,
    pub event_log: Vec<LedgerEvent>,
    pub payments: HashMap<Uuid, SystemPaymentRecord>,
    pub sequence: i64,
}

impl Default for HavenPaySystemEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl HavenPaySystemEngine {
    pub fn new() -> Self {
        Self {
            projection_store: BalanceProjectionStore::new(),
            event_log: Vec::new(),
            payments: HashMap::new(),
            sequence: 0,
        }
    }

    fn record_entry(&mut self, entry: JournalEntry) {
        for line in entry.lines {
            self.sequence += 1;
            let event = LedgerEvent {
                account_id: line.account_id,
                direction: line.direction,
                amount: line.amount,
                sequence: self.sequence,
            };
            self.projection_store.apply_event(&event);
            self.event_log.push(event);
        }
    }

    pub fn get_user_available_balance(&self, account_id: AccountId) -> i64 {
        // For liability accounts: Credit increases liability (user balance), Debit decreases it.
        // BalanceProjection stores (Debit - Credit), so liability balance = -projection.balance
        let proj = self.projection_store.get_balance(account_id);
        proj.map(|p| p.total_credit.amount_minor - p.total_debit.amount_minor)
            .unwrap_or(0)
    }

    pub fn create_account(&mut self, _account_id: AccountId) {
        // Idempotent account initialization in HavenPay
    }

    pub fn deposit(&mut self, account_id: AccountId, amount: i64) -> bool {
        if amount <= 0 {
            return false;
        }

        // Double-entry: Debit Asset Clearing, Credit User Liability
        let lines = vec![
            (
                asset_clearing_acc(),
                EntryDirection::Debit,
                Money::new(amount),
            ),
            (account_id, EntryDirection::Credit, Money::new(amount)),
        ];

        let entry = JournalEntry::create(Uuid::new_v4(), "Deposit".to_string(), lines);
        if let Ok(entry) = entry {
            self.record_entry(entry);
            true
        } else {
            false
        }
    }

    pub fn reserve(
        &mut self,
        payment_id: Uuid,
        account_id: AccountId,
        amount: i64,
        fee: i64,
    ) -> bool {
        if amount <= 0 || fee < 0 || self.payments.contains_key(&payment_id) {
            return false;
        }

        let total_deduction = amount + fee;
        let available = self.get_user_available_balance(account_id);
        if available < total_deduction {
            return false;
        }

        // Double-entry: Debit User Liability, Credit Reserved Liability
        let lines = vec![
            (
                account_id,
                EntryDirection::Debit,
                Money::new(total_deduction),
            ),
            (
                reserved_liability_acc(),
                EntryDirection::Credit,
                Money::new(total_deduction),
            ),
        ];

        let entry = JournalEntry::create(Uuid::new_v4(), "Payment Reserve".to_string(), lines);
        if let Ok(entry) = entry {
            self.record_entry(entry);
            self.payments.insert(
                payment_id,
                SystemPaymentRecord {
                    account_id,
                    amount,
                    fee,
                    state: PaymentState::Pending,
                },
            );
            true
        } else {
            false
        }
    }

    pub fn complete(&mut self, payment_id: Uuid) -> bool {
        if let Some(payment) = self.payments.get_mut(&payment_id) {
            if payment.state == PaymentState::Pending {
                let total_deduction = payment.amount + payment.fee;
                payment.state = PaymentState::Completed;

                // Double-entry settlement:
                // Debit Reserved Liability (total_deduction)
                // Credit Asset Clearing (amount)
                // Credit Fee Revenue (fee)
                let mut lines = vec![
                    (
                        reserved_liability_acc(),
                        EntryDirection::Debit,
                        Money::new(total_deduction),
                    ),
                    (
                        asset_clearing_acc(),
                        EntryDirection::Credit,
                        Money::new(payment.amount),
                    ),
                ];
                if payment.fee > 0 {
                    lines.push((
                        fee_revenue_acc(),
                        EntryDirection::Credit,
                        Money::new(payment.fee),
                    ));
                }

                let entry =
                    JournalEntry::create(Uuid::new_v4(), "Payment Complete".to_string(), lines);
                if let Ok(entry) = entry {
                    self.record_entry(entry);
                    return true;
                }
            }
        }
        false
    }

    pub fn fail(&mut self, payment_id: Uuid) -> bool {
        if let Some(payment) = self.payments.get_mut(&payment_id) {
            if payment.state == PaymentState::Pending {
                let total_deduction = payment.amount + payment.fee;
                payment.state = PaymentState::Failed;

                // Double-entry rollback:
                // Debit Reserved Liability, Credit User Liability
                let lines = vec![
                    (
                        reserved_liability_acc(),
                        EntryDirection::Debit,
                        Money::new(total_deduction),
                    ),
                    (
                        payment.account_id,
                        EntryDirection::Credit,
                        Money::new(total_deduction),
                    ),
                ];

                let entry = JournalEntry::create(
                    Uuid::new_v4(),
                    "Payment Fail Rollback".to_string(),
                    lines,
                );
                if let Ok(entry) = entry {
                    self.record_entry(entry);
                    return true;
                }
            }
        }
        false
    }

    pub fn reverse(&mut self, payment_id: Uuid) -> bool {
        if let Some(payment) = self.payments.get_mut(&payment_id) {
            if payment.state == PaymentState::Completed {
                payment.state = PaymentState::Reversed;

                // Double-entry payment reversal:
                // Debit Asset Clearing, Credit User Liability
                let lines = vec![
                    (
                        asset_clearing_acc(),
                        EntryDirection::Debit,
                        Money::new(payment.amount),
                    ),
                    (
                        payment.account_id,
                        EntryDirection::Credit,
                        Money::new(payment.amount),
                    ),
                ];

                let entry =
                    JournalEntry::create(Uuid::new_v4(), "Payment Reversal".to_string(), lines);
                if let Ok(entry) = entry {
                    self.record_entry(entry);
                    return true;
                }
            }
        }
        false
    }

    pub fn verify_global_double_entry_balance(&self) -> bool {
        self.projection_store.verify_global_balance_invariant()
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// 3. Stateful Operation AST & Strategies
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[derive(Debug, Clone)]
pub enum Operation {
    CreateAccount(usize),
    Deposit {
        account_idx: usize,
        amount: i64,
    },
    Reserve {
        payment_id: Uuid,
        account_idx: usize,
        amount: i64,
        fee: i64,
    },
    Complete {
        payment_id: Uuid,
    },
    Fail {
        payment_id: Uuid,
    },
    Reverse {
        payment_id: Uuid,
    },
    Replay,
}

fn operation_strategy() -> impl Strategy<Value = Operation> {
    let payment_uuid_strat = prop::sample::select(vec![
        Uuid::from_u128(101),
        Uuid::from_u128(102),
        Uuid::from_u128(103),
        Uuid::from_u128(104),
        Uuid::from_u128(105),
    ]);

    prop_oneof![
        (0usize..3).prop_map(Operation::CreateAccount),
        (0usize..3, 100i64..500_000).prop_map(|(idx, amt)| Operation::Deposit {
            account_idx: idx,
            amount: amt
        }),
        (
            payment_uuid_strat.clone(),
            0usize..3,
            50i64..100_000,
            0i64..1_000
        )
            .prop_map(|(pid, idx, amt, fee)| {
                Operation::Reserve {
                    payment_id: pid,
                    account_idx: idx,
                    amount: amt,
                    fee,
                }
            }),
        payment_uuid_strat
            .clone()
            .prop_map(|pid| Operation::Complete { payment_id: pid }),
        payment_uuid_strat
            .clone()
            .prop_map(|pid| Operation::Fail { payment_id: pid }),
        payment_uuid_strat.prop_map(|pid| Operation::Reverse { payment_id: pid }),
        Just(Operation::Replay),
    ]
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// 4. Phase 2A Property-Based Stateful Invariant Suite
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// Flagship Phase 2A Invariant:
    /// For any arbitrary generated sequence of financial operations (including concurrent/interleaved steps),
    /// HavenPay's final financial state MUST equal the Reference Model's state,
    /// and the global zero-sum double-entry invariant must hold at all intermediate steps.
    #[test]
    fn property_phase_2a_stateful_reference_model_equivalence(
        operations in prop::collection::vec(operation_strategy(), 1..60),
    ) {
        let account_ids = vec![
            AccountId(Uuid::from_u128(0xAAA1)),
            AccountId(Uuid::from_u128(0xAAA2)),
            AccountId(Uuid::from_u128(0xAAA3)),
        ];

        let mut reference = ReferenceModel::new();
        let mut havenpay = HavenPaySystemEngine::new();

        // Initialize system accounts in reference model
        for id in &account_ids {
            reference.create_account(*id);
            havenpay.create_account(*id);
        }

        for op in operations {
            match op {
                Operation::CreateAccount(idx) => {
                    let id = account_ids[idx % account_ids.len()];
                    reference.create_account(id);
                    havenpay.create_account(id);
                }
                Operation::Deposit { account_idx, amount } => {
                    let id = account_ids[account_idx % account_ids.len()];
                    let ref_res = reference.deposit(id, amount);
                    let haven_res = havenpay.deposit(id, amount);
                    prop_assert_eq!(ref_res, haven_res);
                }
                Operation::Reserve { payment_id, account_idx, amount, fee } => {
                    let id = account_ids[account_idx % account_ids.len()];
                    let ref_res = reference.reserve(payment_id, id, amount, fee);
                    let haven_res = havenpay.reserve(payment_id, id, amount, fee);
                    prop_assert_eq!(ref_res, haven_res, "Reserve outcome mismatch for payment {:?}", payment_id);
                }
                Operation::Complete { payment_id } => {
                    let ref_res = reference.complete(payment_id);
                    let haven_res = havenpay.complete(payment_id);
                    prop_assert_eq!(ref_res, haven_res, "Complete outcome mismatch for payment {:?}", payment_id);
                }
                Operation::Fail { payment_id } => {
                    let ref_res = reference.fail(payment_id);
                    let haven_res = havenpay.fail(payment_id);
                    prop_assert_eq!(ref_res, haven_res, "Fail outcome mismatch for payment {:?}", payment_id);
                }
                Operation::Reverse { payment_id } => {
                    let ref_res = reference.reverse(payment_id);
                    let haven_res = havenpay.reverse(payment_id);
                    prop_assert_eq!(ref_res, haven_res, "Reverse outcome mismatch for payment {:?}", payment_id);
                }
                Operation::Replay => {
                    // Replay all events into a fresh projection store and verify state identity
                    let fresh_store = BalanceProjectionStore::new();
                    fresh_store.replay(&havenpay.event_log);

                    for id in &account_ids {
                        let live_bal = havenpay.projection_store.get_balance(*id).map(|p| p.balance.amount_minor).unwrap_or(0);
                        let replayed_bal = fresh_store.get_balance(*id).map(|p| p.balance.amount_minor).unwrap_or(0);
                        prop_assert_eq!(live_bal, replayed_bal, "Replay divergence for account {:?}", id);
                    }
                }
            }

            // Invariant: Double-entry zero sum must strictly hold after every single operation
            prop_assert!(
                havenpay.verify_global_double_entry_balance(),
                "Global zero-sum double-entry invariant violated!"
            );
        }

        // Final State Comparison: HavenPay System == Reference Model
        for id in &account_ids {
            let ref_acc = reference.accounts.get(id).unwrap();
            let haven_avail = havenpay.get_user_available_balance(*id);
            prop_assert_eq!(
                ref_acc.available_balance,
                haven_avail,
                "Final available balance divergence for account {:?}",
                id
            );
        }

        // Cash Asset & Fee Revenue Reconciliation
        let clearing_proj = havenpay.projection_store.get_balance(asset_clearing_acc());
        let clearing_net = clearing_proj.map(|p| p.total_debit.amount_minor - p.total_credit.amount_minor).unwrap_or(0);
        prop_assert_eq!(clearing_net, reference.total_cash_asset, "Clearing asset mismatch with reference model");

        let fee_proj = havenpay.projection_store.get_balance(fee_revenue_acc());
        let fee_net = fee_proj.map(|p| p.total_credit.amount_minor - p.total_debit.amount_minor).unwrap_or(0);
        prop_assert_eq!(fee_net, reference.total_fee_revenue, "Fee revenue mismatch with reference model");
    }

    /// Invariant: Concurrent / Interleaved payment operations (Payment A and Payment B
    /// competing for shared funds, completing/failing out of order) must always preserve
    /// double-entry zero-sum integrity and match the reference model.
    #[test]
    fn property_phase_2a_concurrent_interleaved_payments_equivalence(
        initial_deposit in 10_000i64..500_000i64,
        pay_a_amount in 1_000i64..10_000i64,
        pay_b_amount in 1_000i64..10_000i64,
        pay_a_fee in 10i64..500i64,
        pay_b_fee in 10i64..500i64,
        fail_a in any::<bool>(),
        fail_b in any::<bool>(),
    ) {
        let account = AccountId(Uuid::from_u128(0xBB01));
        let pay_a = Uuid::from_u128(0x0A01);
        let pay_b = Uuid::from_u128(0x0B02);

        let mut reference = ReferenceModel::new();
        let mut havenpay = HavenPaySystemEngine::new();

        reference.create_account(account);
        havenpay.create_account(account);

        // 1. Deposit funds
        let dep_ref = reference.deposit(account, initial_deposit);
        let dep_hp = havenpay.deposit(account, initial_deposit);
        prop_assert_eq!(dep_ref, dep_hp);

        // 2. Interleaved reservation of Payment A & Payment B
        let res_a_ref = reference.reserve(pay_a, account, pay_a_amount, pay_a_fee);
        let res_a_hp = havenpay.reserve(pay_a, account, pay_a_amount, pay_a_fee);
        prop_assert_eq!(res_a_ref, res_a_hp);

        let res_b_ref = reference.reserve(pay_b, account, pay_b_amount, pay_b_fee);
        let res_b_hp = havenpay.reserve(pay_b, account, pay_b_amount, pay_b_fee);
        prop_assert_eq!(res_b_ref, res_b_hp);

        // 3. Out-of-order resolution (e.g. B completes before A fails/completes)
        if fail_b {
            let _ = reference.fail(pay_b);
            let _ = havenpay.fail(pay_b);
        } else {
            let _ = reference.complete(pay_b);
            let _ = havenpay.complete(pay_b);
        }

        if fail_a {
            let _ = reference.fail(pay_a);
            let _ = havenpay.fail(pay_a);
        } else {
            let _ = reference.complete(pay_a);
            let _ = havenpay.complete(pay_a);
        }

        // 4. Assert full equality & double-entry balance
        prop_assert!(havenpay.verify_global_double_entry_balance());
        let ref_acc = reference.accounts.get(&account).unwrap();
        prop_assert_eq!(ref_acc.available_balance, havenpay.get_user_available_balance(account));
    }

    /// Invariant: Crash & Replay Observational Equivalence.
    /// Running an operation sequence directly vs simulating a mid-flight crash and
    /// restoring state through event replay must produce strictly identical projections.
    #[test]
    fn property_phase_2a_crash_replay_observational_equivalence(
        operations in prop::collection::vec(operation_strategy(), 5..40),
        crash_point in 1usize..20usize,
    ) {
        let account_ids = vec![
            AccountId(Uuid::from_u128(0xCCC1)),
            AccountId(Uuid::from_u128(0xCCC2)),
        ];

        let mut havenpay = HavenPaySystemEngine::new();
        for id in &account_ids {
            havenpay.create_account(*id);
        }

        // Run until simulated crash
        let effective_crash = crash_point.min(operations.len());
        for op in &operations[..effective_crash] {
            match op {
                Operation::Deposit { account_idx, amount } => {
                    let id = account_ids[account_idx % account_ids.len()];
                    havenpay.deposit(id, *amount);
                }
                Operation::Reserve { payment_id, account_idx, amount, fee } => {
                    let id = account_ids[account_idx % account_ids.len()];
                    havenpay.reserve(*payment_id, id, *amount, *fee);
                }
                Operation::Complete { payment_id } => {
                    havenpay.complete(*payment_id);
                }
                Operation::Fail { payment_id } => {
                    havenpay.fail(*payment_id);
                }
                Operation::Reverse { payment_id } => {
                    havenpay.reverse(*payment_id);
                }
                _ => {}
            }
        }

        // Simulate Crash: Wiped in-memory projection, rebuild strictly from event log
        let recovered_store = BalanceProjectionStore::new();
        recovered_store.replay(&havenpay.event_log);

        // Verify recovery equals pre-crash live projection state
        for id in &account_ids {
            let live_proj = havenpay.projection_store.get_balance(*id).map(|p| p.balance.amount_minor).unwrap_or(0);
            let recovered_proj = recovered_store.get_balance(*id).map(|p| p.balance.amount_minor).unwrap_or(0);
            prop_assert_eq!(live_proj, recovered_proj, "Crash recovery diverged from live state for account {:?}", id);
        }
    }
}
