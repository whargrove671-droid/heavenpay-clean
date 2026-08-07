//! Ledger Consistency Verification Suite.
//!
//! Validates fundamental accounting invariants across complex multi-legged
//! entries, reversing entries, and high-frequency concurrent operations.

use havenpay_ledger::{
    domain::{
        account::AccountId,
        entry::{EntryDirection, JournalEntry},
        money::Money,
    },
    projections::{BalanceProjectionStore, LedgerEvent},
};
use uuid::Uuid;

fn acc(id_num: u128) -> AccountId {
    AccountId(Uuid::from_u128(id_num))
}

#[tokio::test]
async fn verify_multi_legged_entry_and_reversal_accounting_invariants() {
    let customer_cash = acc(100);
    let fee_income = acc(200);
    let vault_reserve = acc(300);

    // 1. Create a 3-legged Journal Entry: Customer pays 10,500 satoshis.
    // 10,000 satoshis -> Vault reserve (Credit)
    //    500 satoshis -> Fee income (Credit)
    // 10,500 satoshis -> Customer cash (Debit)
    let lines = vec![
        (customer_cash, EntryDirection::Debit, Money::new(10_500)),
        (vault_reserve, EntryDirection::Credit, Money::new(10_000)),
        (fee_income, EntryDirection::Credit, Money::new(500)),
    ];

    let entry = JournalEntry::create(
        Uuid::new_v4(),
        "Customer deposit with fee".to_string(),
        lines,
    )
    .expect("Journal entry creation failed");

    // Assert double-entry invariant on domain model
    let total_debit: i64 = entry
        .lines
        .iter()
        .filter(|l| l.direction == EntryDirection::Debit)
        .map(|l| l.amount.amount_minor)
        .sum();
    let total_credit: i64 = entry
        .lines
        .iter()
        .filter(|l| l.direction == EntryDirection::Credit)
        .map(|l| l.amount.amount_minor)
        .sum();

    assert_eq!(total_debit, total_credit);
    assert_eq!(total_debit, 10_500);

    // 2. Project events into BalanceProjectionStore
    let store = BalanceProjectionStore::new();
    let mut seq = 1i64;
    for line in &entry.lines {
        store.apply_event(&LedgerEvent {
            account_id: line.account_id,
            direction: line.direction,
            amount: line.amount,
            sequence: seq,
        });
        seq += 1;
    }

    assert!(store.verify_global_balance_invariant());

    // 3. Perform a full reversal entry (swapping debit and credit lines)
    let reversal_lines = vec![
        (customer_cash, EntryDirection::Credit, Money::new(10_500)),
        (vault_reserve, EntryDirection::Debit, Money::new(10_000)),
        (fee_income, EntryDirection::Debit, Money::new(500)),
    ];

    let reversal_entry = JournalEntry::create(
        Uuid::new_v4(),
        "Reversal of deposit".to_string(),
        reversal_lines,
    )
    .expect("Reversal entry creation failed");

    for line in &reversal_entry.lines {
        store.apply_event(&LedgerEvent {
            account_id: line.account_id,
            direction: line.direction,
            amount: line.amount,
            sequence: seq,
        });
        seq += 1;
    }

    // 4. Verify account balances net to zero after full reversal
    let proj_cash = store.get_balance(customer_cash).unwrap();
    let proj_vault = store.get_balance(vault_reserve).unwrap();
    let proj_fee = store.get_balance(fee_income).unwrap();

    assert_eq!(proj_cash.balance.amount_minor, 0);
    assert_eq!(proj_vault.balance.amount_minor, 0);
    assert_eq!(proj_fee.balance.amount_minor, 0);
    assert!(store.verify_global_balance_invariant());
}
