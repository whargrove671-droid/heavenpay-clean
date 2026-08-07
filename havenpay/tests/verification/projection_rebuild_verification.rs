//! Projection Rebuild & Snapshot Recovery Verification Suite.
//!
//! Validates snapshot creation, snapshot restoration, and partial sequence
//! rebuilding without service downtime or projection corruption.

use havenpay_ledger::{
    domain::{account::AccountId, entry::EntryDirection, money::Money},
    projections::{BalanceProjectionStore, LedgerEvent},
};
use uuid::Uuid;

fn acc(id_num: u128) -> AccountId {
    AccountId(Uuid::from_u128(id_num))
}

#[tokio::test]
async fn verify_projection_snapshot_restoration_and_partial_rebuild() {
    let source_acc = acc(1001);
    let target_acc = acc(2002);

    let store = BalanceProjectionStore::new();
    let mut history: Vec<LedgerEvent> = Vec::new();

    // 1. Generate 100 historical transactions (sequences 1 to 200)
    for seq in (1..=200).step_by(2) {
        let e_debit = LedgerEvent {
            account_id: source_acc,
            direction: EntryDirection::Debit,
            amount: Money::new(1000),
            sequence: seq,
        };
        let e_credit = LedgerEvent {
            account_id: target_acc,
            direction: EntryDirection::Credit,
            amount: Money::new(1000),
            sequence: seq + 1,
        };

        store.apply_event(&e_debit);
        store.apply_event(&e_credit);

        history.push(e_debit);
        history.push(e_credit);
    }

    // 2. Capture a point-in-time snapshot
    let snapshot = store.take_snapshot();
    assert_eq!(snapshot.len(), 2);

    // 3. Create a fresh target store and restore from snapshot
    let restored_store = BalanceProjectionStore::new();
    restored_store.restore_snapshot(snapshot);

    let orig_source = store.get_balance(source_acc).unwrap();
    let rest_source = restored_store.get_balance(source_acc).unwrap();
    assert_eq!(orig_source.balance.amount_minor, rest_source.balance.amount_minor);
    assert_eq!(orig_source.entry_count, rest_source.entry_count);

    // 4. Generate 50 new transactions (sequences 201 to 300)
    for seq in (201..=300).step_by(2) {
        let e_debit = LedgerEvent {
            account_id: source_acc,
            direction: EntryDirection::Debit,
            amount: Money::new(500),
            sequence: seq,
        };
        let e_credit = LedgerEvent {
            account_id: target_acc,
            direction: EntryDirection::Credit,
            amount: Money::new(500),
            sequence: seq + 1,
        };

        store.apply_event(&e_debit);
        history.push(e_debit);
        history.push(e_credit);
    }

    // 5. Test partial sequence replay starting from sequence 201 into restored_store
    restored_store.replay_from_sequence(201, &history);

    // 6. Prove zero divergence after catch-up replay
    let final_orig = store.get_balance(source_acc).unwrap();
    let final_rest = restored_store.get_balance(source_acc).unwrap();
    assert_eq!(final_orig.balance.amount_minor, final_rest.balance.amount_minor);
    assert!(restored_store.verify_global_balance_invariant());
}
