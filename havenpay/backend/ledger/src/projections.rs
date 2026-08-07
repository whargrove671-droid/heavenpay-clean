//! CQRS Read-model Projections for Ledger.
//!
//! Provides read-optimized balance projections updated asynchronously
//! from domain events or journal entries.

use crate::domain::{account::AccountId, money::Money};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::RwLock;

/// Read-model projection for an account's live calculated balance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountBalanceProjection {
    pub account_id: AccountId,
    pub balance: Money,
    pub total_debit: Money,
    pub total_credit: Money,
}

/// In-memory CQRS read-model balance projection store.
pub struct BalanceProjectionStore {
    projections: RwLock<HashMap<AccountId, AccountBalanceProjection>>,
}

impl BalanceProjectionStore {
    pub fn new() -> Self {
        Self {
            projections: RwLock::new(HashMap::new()),
        }
    }

    pub fn record_line(&self, account_id: AccountId, is_debit: bool, amount: Money) {
        let mut map = self.projections.write().unwrap();
        let entry = map.entry(account_id).or_insert_with(|| AccountBalanceProjection {
            account_id,
            balance: Money::new(0),
            total_debit: Money::new(0),
            total_credit: Money::new(0),
        });

        if is_debit {
            entry.total_debit = Money::new(entry.total_debit.amount_minor + amount.amount_minor);
        } else {
            entry.total_credit = Money::new(entry.total_credit.amount_minor + amount.amount_minor);
        }

        entry.balance = Money::new(entry.total_debit.amount_minor - entry.total_credit.amount_minor);
    }

    pub fn get_balance(&self, account_id: AccountId) -> Option<AccountBalanceProjection> {
        let map = self.projections.read().unwrap();
        map.get(&account_id).cloned()
    }
}

impl Default for BalanceProjectionStore {
    fn default() -> Self {
        Self::new()
    }
}
