//! Reconciliation & Disaster Recovery Verification Suite.
//!
//! Validates end-to-end accounting reconciliation integrity across multi-account
//! transactions, simulating disaster recovery scenarios and state rebuilds.

use havenpay_ledger::{
    domain::{account::AccountId, entry::EntryDirection, money::Money},
    projections::{BalanceProjectionStore, LedgerEvent},
};
use uuid::Uuid;

fn acc(id_num: u128) -> AccountId {
    AccountId(Uuid::from_u128(id_num))
}

#[tokio::test]
async fn verify_disaster_recovery_rebuild_from_scratch_restores_reconciliation() {
    let clearing_account = acc(10001);
    let store = BalanceProjectionStore::new();

    // 1. Simulate 200 participants depositing into a clearing account
    let mut total_deposited = 0i64;
    let mut events = Vec::new();
    let mut seq = 1i64;

    for i in 1..=200 {
        let participant_account = acc(i);
        let deposit_amount = (i * 250) as i64;
        total_deposited += deposit_amount;

        let e_dep = LedgerEvent {
            account_id: participant_account,
            direction: EntryDirection::Debit,
            amount: Money::new(deposit_amount),
            sequence: seq,
        };
        seq += 1;

        let e_clear = LedgerEvent {
            account_id: clearing_account,
            direction: EntryDirection::Credit,
            amount: Money::new(deposit_amount),
            sequence: seq,
        };
        seq += 1;

        store.apply_event(&e_dep);
        store.apply_event(&e_clear);

        events.push(e_dep);
        events.push(e_clear);
    }

    // 2. Perform reconciliation audit on live store
    assert!(store.verify_global_balance_invariant());

    let clearing_bal = store.get_balance(clearing_account).unwrap();
    assert_eq!(clearing_bal.total_credit.amount_minor, total_deposited);

    // 3. Simulate Total Node Loss / Disaster Recovery: Cold rebuild from event log
    let dr_store = BalanceProjectionStore::new();
    dr_store.replay(&events);

    // 4. Assert full disaster recovery reconciliation
    assert!(
        dr_store.verify_global_balance_invariant(),
        "DR store failed accounting reconciliation audit"
    );

    let dr_clearing_bal = dr_store.get_balance(clearing_account).unwrap();
    assert_eq!(
        dr_clearing_bal.total_credit.amount_minor,
        clearing_bal.total_credit.amount_minor
    );
    assert_eq!(
        dr_clearing_bal.balance.amount_minor,
        clearing_bal.balance.amount_minor
    );
}
