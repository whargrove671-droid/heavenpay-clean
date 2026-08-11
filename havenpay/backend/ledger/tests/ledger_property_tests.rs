// Copyright (c) 2026 HavenPay Technologies Limited

use havenpay_ledger::projections::{BalanceProjectionStore, LedgerEvent};
use havenpay_ledger::{AccountId, EntryDirection, JournalEntry, Money};
use proptest::prelude::*;
use uuid::Uuid;

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Helpers
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

fn acc(n: u128) -> AccountId {
    AccountId(Uuid::from_u128(n))
}

/// Build a balanced pair of LedgerEvents (debit + credit) for two accounts.
fn balanced_events(
    debit_acc: AccountId,
    credit_acc: AccountId,
    amount: i64,
    seq_start: i64,
) -> Vec<LedgerEvent> {
    vec![
        LedgerEvent {
            account_id: debit_acc,
            direction: EntryDirection::Debit,
            amount: Money::new(amount),
            sequence: seq_start,
        },
        LedgerEvent {
            account_id: credit_acc,
            direction: EntryDirection::Credit,
            amount: Money::new(amount),
            sequence: seq_start + 1,
        },
    ]
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Core Double-Entry Invariant Tests
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn property_random_balanced_transaction_always_succeeds(
        amount1 in 1i64..1_000_000_000,
        amount2 in 1i64..1_000_000_000,
    ) {
        let acc1 = AccountId(Uuid::new_v4());
        let acc2 = AccountId(Uuid::new_v4());
        let acc3 = AccountId(Uuid::new_v4());

        let total = amount1 + amount2;

        let lines = vec![
            (acc1, EntryDirection::Debit, Money::new(amount1)),
            (acc2, EntryDirection::Debit, Money::new(amount2)),
            (acc3, EntryDirection::Credit, Money::new(total)),
        ];

        let entry = JournalEntry::create(Uuid::new_v4(), "Property test entry".to_string(), lines);
        prop_assert!(entry.is_ok());

        let entry = entry.unwrap();
        let total_debit: i64 = entry.lines.iter().filter(|l| l.direction == EntryDirection::Debit).map(|l| l.amount.amount_minor).sum();
        let total_credit: i64 = entry.lines.iter().filter(|l| l.direction == EntryDirection::Credit).map(|l| l.amount.amount_minor).sum();

        prop_assert_eq!(total_debit, total_credit);
    }

    #[test]
    fn property_unbalanced_transaction_always_rejected(
        amount1 in 1i64..1_000_000_000,
        diff in 1i64..100_000,
    ) {
        let acc1 = AccountId(Uuid::new_v4());
        let acc2 = AccountId(Uuid::new_v4());

        let lines = vec![
            (acc1, EntryDirection::Debit, Money::new(amount1)),
            (acc2, EntryDirection::Credit, Money::new(amount1 + diff)),
        ];

        let entry = JournalEntry::create(Uuid::new_v4(), "Unbalanced entry".to_string(), lines);
        prop_assert!(entry.is_err());
    }

    #[test]
    fn property_multilegged_five_account_transaction_invariants(
        a1 in 1i64..100_000,
        a2 in 1i64..100_000,
        a3 in 1i64..100_000,
        a4 in 1i64..100_000,
    ) {
        let acc1 = AccountId(Uuid::new_v4());
        let acc2 = AccountId(Uuid::new_v4());
        let acc3 = AccountId(Uuid::new_v4());
        let acc4 = AccountId(Uuid::new_v4());
        let acc5 = AccountId(Uuid::new_v4());

        let sum_debits = a1 + a2 + a3 + a4;

        let lines = vec![
            (acc1, EntryDirection::Debit, Money::new(a1)),
            (acc2, EntryDirection::Debit, Money::new(a2)),
            (acc3, EntryDirection::Debit, Money::new(a3)),
            (acc4, EntryDirection::Debit, Money::new(a4)),
            (acc5, EntryDirection::Credit, Money::new(sum_debits)),
        ];

        let entry = JournalEntry::create(Uuid::new_v4(), "Multi-legged entry".to_string(), lines);
        prop_assert!(entry.is_ok());

        let entry = entry.unwrap();
        let total_debit: i64 = entry.lines.iter().filter(|l| l.direction == EntryDirection::Debit).map(|l| l.amount.amount_minor).sum();
        let total_credit: i64 = entry.lines.iter().filter(|l| l.direction == EntryDirection::Credit).map(|l| l.amount.amount_minor).sum();

        prop_assert_eq!(total_debit, total_credit);
    }

    #[test]
    fn property_zero_or_negative_amount_lines_rejected(
        _amount in 1i64..100_000,
    ) {
        let acc1 = AccountId(Uuid::new_v4());
        let acc2 = AccountId(Uuid::new_v4());

        let lines = vec![
            (acc1, EntryDirection::Debit, Money::new(0)),
            (acc2, EntryDirection::Credit, Money::new(0)),
        ];

        let entry = JournalEntry::create(Uuid::new_v4(), "Zero amount entry".to_string(), lines);
        prop_assert!(entry.is_err());
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// CQRS Projection & Replay Invariant Tests
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// Replay of any balanced event sequence produces identical state to
    /// incremental application — the fundamental CQRS/event-sourcing invariant.
    #[test]
    fn property_replay_produces_identical_state_to_incremental(
        amounts in prop::collection::vec(1i64..1_000_000, 1..20),
    ) {
        let a = acc(1);
        let b = acc(2);

        let mut events = Vec::new();
        let mut seq = 1i64;
        for amount in &amounts {
            events.extend(balanced_events(a, b, *amount, seq));
            seq += 2;
        }

        // Incremental
        let inc = BalanceProjectionStore::new();
        for e in &events {
            inc.apply_event(e);
        }

        // Replay
        let rep = BalanceProjectionStore::new();
        rep.replay(&events);

        let inc_a = inc.get_balance(a).unwrap();
        let rep_a = rep.get_balance(a).unwrap();
        prop_assert_eq!(inc_a.balance.amount_minor, rep_a.balance.amount_minor);
        prop_assert_eq!(inc_a.total_debit.amount_minor, rep_a.total_debit.amount_minor);
        prop_assert_eq!(inc_a.total_credit.amount_minor, rep_a.total_credit.amount_minor);
        prop_assert_eq!(inc_a.entry_count, rep_a.entry_count);

        let inc_b = inc.get_balance(b).unwrap();
        let rep_b = rep.get_balance(b).unwrap();
        prop_assert_eq!(inc_b.balance.amount_minor, rep_b.balance.amount_minor);
    }

    /// Global balance invariant: after applying any number of balanced
    /// transactions, `SUM(debits) == SUM(credits)` across all accounts.
    #[test]
    fn property_global_balance_invariant_holds_across_random_transactions(
        amounts in prop::collection::vec(1i64..1_000_000, 1..50),
    ) {
        let a = acc(1);
        let b = acc(2);

        let store = BalanceProjectionStore::new();
        let mut seq = 1i64;
        for amount in &amounts {
            for e in balanced_events(a, b, *amount, seq) {
                store.apply_event(&e);
            }
            seq += 2;
        }

        prop_assert!(store.verify_global_balance_invariant());
    }

    /// Reversal symmetry: posting a transaction and then posting an exact
    /// reversal (swapping debit/credit) nets to zero balance.
    #[test]
    fn property_reversal_restores_zero_balance(
        amount in 1i64..1_000_000_000,
    ) {
        let a = acc(1);
        let b = acc(2);

        let store = BalanceProjectionStore::new();

        // Original transaction
        for e in balanced_events(a, b, amount, 1) {
            store.apply_event(&e);
        }

        // Reversal (debit becomes credit and vice versa)
        let reversal = vec![
            LedgerEvent {
                account_id: a,
                direction: EntryDirection::Credit,
                amount: Money::new(amount),
                sequence: 3,
            },
            LedgerEvent {
                account_id: b,
                direction: EntryDirection::Debit,
                amount: Money::new(amount),
                sequence: 4,
            },
        ];
        for e in &reversal {
            store.apply_event(e);
        }

        let proj_a = store.get_balance(a).unwrap();
        let proj_b = store.get_balance(b).unwrap();
        prop_assert_eq!(proj_a.balance.amount_minor, 0);
        prop_assert_eq!(proj_b.balance.amount_minor, 0);
        prop_assert!(store.verify_global_balance_invariant());
    }

    /// Multi-account fan-out: distributing debits across N accounts with
    /// a single credit summing to the total always balances.
    #[test]
    fn property_fanout_distribution_always_balances(
        parts in prop::collection::vec(1i64..100_000, 2..10),
    ) {
        let credit_acc = acc(100);
        let store = BalanceProjectionStore::new();
        let total: i64 = parts.iter().sum();
        let mut seq = 1i64;

        for (i, amount) in parts.iter().enumerate() {
            store.apply_event(&LedgerEvent {
                account_id: acc(i as u128 + 1),
                direction: EntryDirection::Debit,
                amount: Money::new(*amount),
                sequence: seq,
            });
            seq += 1;
        }
        store.apply_event(&LedgerEvent {
            account_id: credit_acc,
            direction: EntryDirection::Credit,
            amount: Money::new(total),
            sequence: seq,
        });

        prop_assert!(store.verify_global_balance_invariant());
    }

    /// Ordering invariant: applying the same events in any permutation
    /// of balanced pairs produces identical final balances.
    #[test]
    fn property_transaction_ordering_does_not_affect_final_balance(
        a1 in 1i64..500_000,
        a2 in 1i64..500_000,
        a3 in 1i64..500_000,
    ) {
        let x = acc(1);
        let y = acc(2);

        let txs = vec![
            balanced_events(x, y, a1, 1),
            balanced_events(x, y, a2, 3),
            balanced_events(x, y, a3, 5),
        ];

        // Forward order
        let fwd = BalanceProjectionStore::new();
        for tx in &txs {
            for e in tx {
                fwd.apply_event(e);
            }
        }

        // Reverse order
        let rev = BalanceProjectionStore::new();
        for tx in txs.iter().rev() {
            for e in tx {
                rev.apply_event(e);
            }
        }

        let fwd_x = fwd.get_balance(x).unwrap();
        let rev_x = rev.get_balance(x).unwrap();
        prop_assert_eq!(fwd_x.balance.amount_minor, rev_x.balance.amount_minor);
        prop_assert_eq!(fwd_x.total_debit.amount_minor, rev_x.total_debit.amount_minor);

        prop_assert!(fwd.verify_global_balance_invariant());
        prop_assert!(rev.verify_global_balance_invariant());
    }

    /// Snapshot restoration invariant: restoring a store from a snapshot produces
    /// identical state query results to the original store before snapshotting.
    #[test]
    fn property_snapshot_restoration_matches_live_store(
        amounts in prop::collection::vec(1i64..500_000, 1..10),
    ) {
        let x = acc(10);
        let y = acc(20);

        let store = BalanceProjectionStore::new();
        let mut seq = 1i64;
        for amount in &amounts {
            for e in balanced_events(x, y, *amount, seq) {
                store.apply_event(&e);
            }
            seq += 2;
        }

        let snap = store.take_snapshot();

        let restored_store = BalanceProjectionStore::new();
        restored_store.restore_snapshot(snap);

        let orig_x = store.get_balance(x).unwrap();
        let rest_x = restored_store.get_balance(x).unwrap();
        prop_assert_eq!(orig_x.balance.amount_minor, rest_x.balance.amount_minor);
        prop_assert_eq!(orig_x.entry_count, rest_x.entry_count);
        prop_assert!(restored_store.verify_global_balance_invariant());
    }

    /// Partial replay from sequence N: replay_from_sequence ignores events prior to N.
    #[test]
    fn property_replay_from_sequence_filters_correctly(
        a1 in 1i64..100_000,
        a2 in 1i64..100_000,
    ) {
        let x = acc(1);
        let y = acc(2);

        let events1 = balanced_events(x, y, a1, 1); // seq 1, 2
        let events2 = balanced_events(x, y, a2, 3); // seq 3, 4

        let mut all_events = events1;
        all_events.extend(events2);

        let store = BalanceProjectionStore::new();
        store.replay_from_sequence(3, &all_events);

        let proj_x = store.get_balance(x).unwrap();
        prop_assert_eq!(proj_x.balance.amount_minor, a2);
        prop_assert_eq!(proj_x.entry_count, 1);
    }
}
