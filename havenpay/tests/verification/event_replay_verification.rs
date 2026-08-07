//! Event Replay Verification Suite.
//!
//! Validates full event log replay against live CQRS balance projections,
//! proving zero balance divergence across high-volume transaction sequences.

use havenpay_ledger::{
    domain::{account::AccountId, entry::EntryDirection, money::Money},
    projections::{AccountBalanceProjection, BalanceProjectionStore, LedgerEvent},
};
use std::collections::HashMap;
use uuid::Uuid;

fn acc(id_num: u128) -> AccountId {
    AccountId(Uuid::from_u128(id_num))
}

#[tokio::test]
async fn verify_full_event_log_replay_has_zero_divergence() {
    let acc1 = acc(100);
    let acc2 = acc(200);
    let acc3 = acc(300);

    let live_store = BalanceProjectionStore::new();
    let mut event_log: Vec<LedgerEvent> = Vec::new();
    let mut sequence = 1i64;

    // Simulate 500 balanced transactions across 3 accounts
    for i in 1..=500 {
        let amount = (i * 150) as i64;
        let (debit_acc, credit_acc) = if i % 2 == 0 {
            (acc1, acc2)
        } else {
            (acc2, acc3)
        };

        let e1 = LedgerEvent {
            account_id: debit_acc,
            direction: EntryDirection::Debit,
            amount: Money::new(amount),
            sequence,
        };
        sequence += 1;

        let e2 = LedgerEvent {
            account_id: credit_acc,
            direction: EntryDirection::Credit,
            amount: Money::new(amount),
            sequence,
        };
        sequence += 1;

        // Apply to live store incrementally
        live_store.apply_event(&e1);
        live_store.apply_event(&e2);

        // Append to event log
        event_log.push(e1);
        event_log.push(e2);
    }

    // Proving step 1: Verify live store invariant
    assert!(
        live_store.verify_global_balance_invariant(),
        "Live store failed global balance invariant"
    );

    // Proving step 2: Cold-start replay into a clean store
    let replay_store = BalanceProjectionStore::new();
    replay_store.replay(&event_log);

    // Proving step 3: Assert identical account projection balances
    let accounts = vec![acc1, acc2, acc3];
    for account_id in accounts {
        let live_bal = live_store.get_balance(account_id).unwrap();
        let replay_bal = replay_store.get_balance(account_id).unwrap();

        assert_eq!(
            live_bal.balance.amount_minor, replay_bal.balance.amount_minor,
            "Balance divergence detected for account {}",
            account_id
        );
        assert_eq!(
            live_bal.total_debit.amount_minor, replay_bal.total_debit.amount_minor,
            "Total debit divergence detected for account {}",
            account_id
        );
        assert_eq!(
            live_bal.total_credit.amount_minor, replay_bal.total_credit.amount_minor,
            "Total credit divergence detected for account {}",
            account_id
        );
        assert_eq!(
            live_bal.entry_count, replay_bal.entry_count,
            "Entry count divergence detected for account {}",
            account_id
        );
    }
}
