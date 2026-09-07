// Copyright (c) 2026 HavenPay Technologies Limited

//! Journal entry and entry lines for double-entry transactions.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::{account::AccountId, money::Money};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EntryId(pub Uuid);

impl std::fmt::Display for EntryId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Direction of an entry line in a journal transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryDirection {
    Debit,
    Credit,
}

impl EntryDirection {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Debit => "debit",
            Self::Credit => "credit",
        }
    }
}

/// A single leg (line) of a journal entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntryLine {
    pub id: Uuid,
    pub entry_id: EntryId,
    pub account_id: AccountId,
    pub direction: EntryDirection,
    pub amount: Money,
}

/// An immutable double-entry transaction record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JournalEntry {
    pub id: EntryId,
    pub idempotency_key: Uuid,
    pub description: String,
    pub lines: Vec<EntryLine>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl JournalEntry {
    /// Maximum number of lines permitted in a single journal entry to prevent resource exhaustion.
    pub const MAX_LINES: usize = 1000;

    /// Create a new transaction after validating the fundamental double-entry invariant:
    /// `SUM(debits) == SUM(credits)` and all amounts are strictly positive.
    pub fn create(
        idempotency_key: Uuid,
        description: String,
        lines: Vec<(AccountId, EntryDirection, Money)>,
    ) -> Result<Self, String> {
        if lines.len() < 2 {
            return Err("journal entry must have at least 2 lines".to_string());
        }
        if lines.len() > Self::MAX_LINES {
            return Err(format!(
                "journal entry lines exceed maximum limit of {}",
                Self::MAX_LINES
            ));
        }

        let entry_id = EntryId(Uuid::new_v4());
        let mut total_debit: i64 = 0;
        let mut total_credit: i64 = 0;
        let mut entry_lines = Vec::with_capacity(lines.len());

        for (account_id, direction, amount) in lines {
            if !amount.is_positive() {
                return Err("entry line amount must be strictly positive".to_string());
            }

            match direction {
                EntryDirection::Debit => {
                    total_debit = total_debit
                        .checked_add(amount.amount_minor)
                        .ok_or_else(|| "arithmetic overflow in total debits".to_string())?;
                }
                EntryDirection::Credit => {
                    total_credit = total_credit
                        .checked_add(amount.amount_minor)
                        .ok_or_else(|| "arithmetic overflow in total credits".to_string())?;
                }
            }

            entry_lines.push(EntryLine {
                id: Uuid::new_v4(),
                entry_id,
                account_id,
                direction,
                amount,
            });
        }

        if total_debit != total_credit {
            return Err(format!(
                "unbalanced journal entry: total debits ({total_debit}) != total credits ({total_credit})"
            ));
        }

        Ok(Self {
            id: entry_id,
            idempotency_key,
            description,
            lines: entry_lines,
            created_at: chrono::Utc::now(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::account::AccountId;

    #[test]
    fn validates_balanced_transaction() {
        let acc1 = AccountId(Uuid::new_v4());
        let acc2 = AccountId(Uuid::new_v4());

        let lines = vec![
            (acc1, EntryDirection::Debit, Money::new(100)),
            (acc2, EntryDirection::Credit, Money::new(100)),
        ];

        let entry = JournalEntry::create(Uuid::new_v4(), "Payment".to_string(), lines);
        assert!(entry.is_ok());
    }

    #[test]
    fn rejects_unbalanced_transaction() {
        let acc1 = AccountId(Uuid::new_v4());
        let acc2 = AccountId(Uuid::new_v4());

        let lines = vec![
            (acc1, EntryDirection::Debit, Money::new(100)),
            (acc2, EntryDirection::Credit, Money::new(50)),
        ];

        let entry = JournalEntry::create(Uuid::new_v4(), "Unbalanced".to_string(), lines);
        assert!(entry.is_err());
    }

    #[test]
    fn rejects_single_line_transaction() {
        let acc1 = AccountId(Uuid::new_v4());
        let lines = vec![(acc1, EntryDirection::Debit, Money::new(100))];

        let entry = JournalEntry::create(Uuid::new_v4(), "Single Line".to_string(), lines);
        assert!(entry.is_err());
    }

    #[test]
    fn rejects_excessive_lines_transaction() {
        let acc1 = AccountId(Uuid::new_v4());
        let acc2 = AccountId(Uuid::new_v4());

        let mut lines = Vec::new();
        for _ in 0..501 {
            lines.push((acc1, EntryDirection::Debit, Money::new(1)));
            lines.push((acc2, EntryDirection::Credit, Money::new(1)));
        }

        let entry = JournalEntry::create(Uuid::new_v4(), "Too many lines".to_string(), lines);
        assert!(entry.is_err());
    }
}
