use havenpay_ledger::{AccountId, EntryDirection, JournalEntry, Money, LedgerError};
use proptest::prelude::*;
use uuid::Uuid;

proptest! {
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
        amount in 1i64..100_000,
    ) {
        let acc1 = AccountId(Uuid::new_v4());
        let acc2 = AccountId(Uuid::new_v4());

        let lines = vec![
            (acc1, EntryDirection::Debit, Money::new(0)),
            (acc2, EntryDirection::Credit, Money::new(0)),
        ];

        let entry = JournalEntry::create(Uuid::new_v4(), "Zero amount entry".to_string(), lines);
        prop_assert!(matches!(entry, Err(LedgerError::InvalidAmount(_))));
    }
}
