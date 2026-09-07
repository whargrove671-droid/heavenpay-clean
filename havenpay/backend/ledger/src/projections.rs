// Copyright (c) 2026 HavenPay Technologies Limited

//! CQRS Read-model Projections for Ledger.
//!
//! Provides read-optimized balance projections updated asynchronously
//! from domain events.  Supports both incremental updates and full
//! replay from the persistent event store.

use crate::domain::{account::AccountId, entry::EntryDirection, money::Money};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::RwLock;

// ── Projection data model ────────────────────────────────────────────────

/// Read-model projection for an account's live calculated balance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountBalanceProjection {
    pub account_id: AccountId,
    pub balance: Money,
    pub total_debit: Money,
    pub total_credit: Money,
    pub last_sequence: i64,
    pub entry_count: u64,
}

/// Immutable event record used for replay into projections.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedgerEvent {
    pub account_id: AccountId,
    pub direction: EntryDirection,
    pub amount: Money,
    pub sequence: i64,
}

// ── Projection store ─────────────────────────────────────────────────────

/// In-memory CQRS read-model balance projection store.
///
/// Processes ledger events (either live or replayed) and maintains
/// per-account balance snapshots.  Thread-safe via `RwLock`.
pub struct BalanceProjectionStore {
    projections: RwLock<HashMap<AccountId, AccountBalanceProjection>>,
}

impl BalanceProjectionStore {
    pub fn new() -> Self {
        Self {
            projections: RwLock::new(HashMap::new()),
        }
    }

    /// Apply a single ledger event to update the projection.
    pub fn apply_event(&self, event: &LedgerEvent) {
        let mut map = self.projections.write().unwrap_or_else(|e| e.into_inner());
        let projection = map
            .entry(event.account_id)
            .or_insert_with(|| AccountBalanceProjection {
                account_id: event.account_id,
                balance: Money::new(0),
                total_debit: Money::new(0),
                total_credit: Money::new(0),
                last_sequence: 0,
                entry_count: 0,
            });

        match event.direction {
            EntryDirection::Debit => {
                projection.total_debit =
                    projection
                        .total_debit
                        .add(event.amount)
                        .unwrap_or_else(|_| {
                            tracing::error!(
                                account_id = %event.account_id,
                                "CRITICAL: debit overflow in projection — saturating"
                            );
                            Money::new(i64::MAX)
                        });
            }
            EntryDirection::Credit => {
                projection.total_credit =
                    projection
                        .total_credit
                        .add(event.amount)
                        .unwrap_or_else(|_| {
                            tracing::error!(
                                account_id = %event.account_id,
                                "CRITICAL: credit overflow in projection — saturating"
                            );
                            Money::new(i64::MAX)
                        });
            }
        }

        projection.balance = projection
            .total_debit
            .sub(projection.total_credit)
            .unwrap_or_else(|_| {
                tracing::error!(
                    account_id = %event.account_id,
                    "CRITICAL: balance overflow in projection — saturating"
                );
                Money::new(i64::MIN)
            });
        projection.last_sequence = event.sequence;
        projection.entry_count += 1;
    }

    /// Record a single entry line (backwards-compatible convenience method).
    pub fn record_line(&self, account_id: AccountId, is_debit: bool, amount: Money) {
        let direction = if is_debit {
            EntryDirection::Debit
        } else {
            EntryDirection::Credit
        };
        self.apply_event(&LedgerEvent {
            account_id,
            direction,
            amount,
            sequence: 0,
        });
    }

    /// Replay a sequence of events, rebuilding all projections from scratch.
    pub fn replay(&self, events: &[LedgerEvent]) {
        // Clear existing projections.
        {
            let mut map = self.projections.write().unwrap_or_else(|e| e.into_inner());
            map.clear();
        }
        // Re-apply every event in order.
        for event in events {
            self.apply_event(event);
        }
    }

    /// Replay events starting from sequence N without wiping earlier valid projections.
    pub fn replay_from_sequence(&self, from_sequence: i64, events: &[LedgerEvent]) {
        for event in events {
            if event.sequence >= from_sequence {
                self.apply_event(event);
            }
        }
    }

    /// Take a zero-downtime snapshot of all projections.
    pub fn take_snapshot(&self) -> HashMap<AccountId, AccountBalanceProjection> {
        let map = self.projections.read().unwrap_or_else(|e| e.into_inner());
        map.clone()
    }

    /// Restore projections state from a previously saved snapshot.
    pub fn restore_snapshot(&self, snapshot: HashMap<AccountId, AccountBalanceProjection>) {
        let mut map = self.projections.write().unwrap_or_else(|e| e.into_inner());
        *map = snapshot;
    }

    /// Get the current balance projection for a specific account.
    pub fn get_balance(&self, account_id: AccountId) -> Option<AccountBalanceProjection> {
        let map = self.projections.read().unwrap_or_else(|e| e.into_inner());
        map.get(&account_id).cloned()
    }

    /// Get all current projections (snapshot alias).
    pub fn snapshot(&self) -> HashMap<AccountId, AccountBalanceProjection> {
        self.take_snapshot()
    }

    /// Verify the fundamental double-entry invariant across all accounts:
    /// `SUM(all debits) == SUM(all credits)`.
    pub fn verify_global_balance_invariant(&self) -> bool {
        let map = self.projections.read().unwrap_or_else(|e| e.into_inner());
        let mut total_debit = 0i64;
        let mut total_credit = 0i64;
        for projection in map.values() {
            total_debit = match total_debit.checked_add(projection.total_debit.amount_minor) {
                Some(v) => v,
                None => return false, // overflow ⇒ invariant violated
            };
            total_credit = match total_credit.checked_add(projection.total_credit.amount_minor) {
                Some(v) => v,
                None => return false,
            };
        }
        total_debit == total_credit
    }
}

impl Default for BalanceProjectionStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn acc(n: u128) -> AccountId {
        AccountId(Uuid::from_u128(n))
    }

    #[test]
    fn apply_event_updates_projection() {
        let store = BalanceProjectionStore::new();
        let account = acc(1);

        store.apply_event(&LedgerEvent {
            account_id: account,
            direction: EntryDirection::Debit,
            amount: Money::new(500),
            sequence: 1,
        });

        let proj = store.get_balance(account).unwrap();
        assert_eq!(proj.total_debit.amount_minor, 500);
        assert_eq!(proj.total_credit.amount_minor, 0);
        assert_eq!(proj.balance.amount_minor, 500);
        assert_eq!(proj.entry_count, 1);
    }

    #[test]
    fn replay_rebuilds_from_scratch() {
        let store = BalanceProjectionStore::new();
        let a = acc(1);
        let b = acc(2);

        // Initial state that will be cleared by replay.
        store.apply_event(&LedgerEvent {
            account_id: a,
            direction: EntryDirection::Debit,
            amount: Money::new(9999),
            sequence: 0,
        });

        let events = vec![
            LedgerEvent {
                account_id: a,
                direction: EntryDirection::Debit,
                amount: Money::new(100),
                sequence: 1,
            },
            LedgerEvent {
                account_id: b,
                direction: EntryDirection::Credit,
                amount: Money::new(100),
                sequence: 2,
            },
        ];

        store.replay(&events);

        let proj_a = store.get_balance(a).unwrap();
        assert_eq!(proj_a.total_debit.amount_minor, 100);

        let proj_b = store.get_balance(b).unwrap();
        assert_eq!(proj_b.total_credit.amount_minor, 100);
    }

    #[test]
    fn global_balance_invariant_holds_when_balanced() {
        let store = BalanceProjectionStore::new();
        let a = acc(1);
        let b = acc(2);

        store.apply_event(&LedgerEvent {
            account_id: a,
            direction: EntryDirection::Debit,
            amount: Money::new(300),
            sequence: 1,
        });
        store.apply_event(&LedgerEvent {
            account_id: b,
            direction: EntryDirection::Credit,
            amount: Money::new(300),
            sequence: 2,
        });

        assert!(store.verify_global_balance_invariant());
    }

    #[test]
    fn global_balance_invariant_fails_when_unbalanced() {
        let store = BalanceProjectionStore::new();
        let a = acc(1);

        store.apply_event(&LedgerEvent {
            account_id: a,
            direction: EntryDirection::Debit,
            amount: Money::new(500),
            sequence: 1,
        });

        assert!(!store.verify_global_balance_invariant());
    }

    #[test]
    fn replay_produces_identical_state_to_incremental() {
        let a = acc(1);
        let b = acc(2);

        let events = vec![
            LedgerEvent {
                account_id: a,
                direction: EntryDirection::Debit,
                amount: Money::new(200),
                sequence: 1,
            },
            LedgerEvent {
                account_id: b,
                direction: EntryDirection::Credit,
                amount: Money::new(200),
                sequence: 2,
            },
            LedgerEvent {
                account_id: a,
                direction: EntryDirection::Debit,
                amount: Money::new(50),
                sequence: 3,
            },
            LedgerEvent {
                account_id: b,
                direction: EntryDirection::Credit,
                amount: Money::new(50),
                sequence: 4,
            },
        ];

        // Incremental
        let inc_store = BalanceProjectionStore::new();
        for e in &events {
            inc_store.apply_event(e);
        }

        // Replay
        let replay_store = BalanceProjectionStore::new();
        replay_store.replay(&events);

        let inc_a = inc_store.get_balance(a).unwrap();
        let rep_a = replay_store.get_balance(a).unwrap();
        assert_eq!(inc_a.balance.amount_minor, rep_a.balance.amount_minor);
        assert_eq!(
            inc_a.total_debit.amount_minor,
            rep_a.total_debit.amount_minor
        );
        assert_eq!(
            inc_a.total_credit.amount_minor,
            rep_a.total_credit.amount_minor
        );

        let inc_b = inc_store.get_balance(b).unwrap();
        let rep_b = replay_store.get_balance(b).unwrap();
        assert_eq!(inc_b.balance.amount_minor, rep_b.balance.amount_minor);
    }
}
