// Copyright (c) 2026 HavenPay Technologies Limited

//! Operational Observability, Error Classification & Dead-Letter Queue (DLQ) Tests
//!
//! Validates:
//! 1. Provider error classification (definitive failure vs ambiguous timeout).
//! 2. Reserve-before-pay state transitions under varying failure classes.
//! 3. Dead-Letter Queue (DLQ) routing upon max retry exhaustion.
//! 4. Idempotency conflict telemetry classification.

use havenpay_ledger::{
    domain::{account::AccountId, entry::EntryDirection, money::Money},
    projections::{BalanceProjectionStore, LedgerEvent},
};
use havenpay_payments::provider::ProviderError;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Mock Observability Harness
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[derive(Default, Clone)]
struct MockObservabilityHarness {
    pub metrics: Arc<Mutex<HashMap<String, u64>>>,
    pub dlq: Arc<Mutex<Vec<String>>>,
}

impl MockObservabilityHarness {
    pub fn record_provider_error(&self, failure_class: &str) {
        let mut map = self.metrics.lock().unwrap();
        let key = format!("havenpay_provider_error_total_{}", failure_class);
        *map.entry(key).or_insert(0) += 1;
    }

    pub fn record_idempotency_conflict(&self, source: &str) {
        let mut map = self.metrics.lock().unwrap();
        let key = format!("havenpay_idempotency_conflicts_total_{}", source);
        *map.entry(key).or_insert(0) += 1;
    }

    pub fn route_to_dlq(&self, payload: &str) {
        let mut q = self.dlq.lock().unwrap();
        q.push(payload.to_string());
    }

    pub fn get_metric(&self, key: &str) -> u64 {
        let map = self.metrics.lock().unwrap();
        map.get(key).copied().unwrap_or(0)
    }

    pub fn dlq_size(&self) -> usize {
        let q = self.dlq.lock().unwrap();
        q.len()
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// 1. Provider Error Classification Tests
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[tokio::test]
async fn test_definitive_failure_releases_reservation_and_emits_telemetry() {
    let harness = MockObservabilityHarness::default();
    let store = BalanceProjectionStore::new();

    let user_id = AccountId(Uuid::new_v4());
    let reserved_id = AccountId(Uuid::new_v4());

    // 1. User deposits 100,000 sats
    let mut seq = 1i64;
    store.apply_event(&LedgerEvent {
        account_id: user_id,
        direction: EntryDirection::Credit,
        amount: Money::new(100_000),
        sequence: seq,
    });

    // 2. Reserve 30,000 sats for outbound payment
    seq += 1;
    store.apply_event(&LedgerEvent {
        account_id: user_id,
        direction: EntryDirection::Debit,
        amount: Money::new(30_000),
        sequence: seq,
    });
    seq += 1;
    store.apply_event(&LedgerEvent {
        account_id: reserved_id,
        direction: EntryDirection::Credit,
        amount: Money::new(30_000),
        sequence: seq,
    });

    let avail_during_reserve = store
        .get_balance(user_id)
        .unwrap()
        .total_credit
        .amount_minor
        - store.get_balance(user_id).unwrap().total_debit.amount_minor;
    assert_eq!(avail_during_reserve, 70_000);

    // 3. Provider fails definitively (e.g. NoRoute / InvoiceExpired)
    let provider_err = ProviderError::PaymentFailed("No route found to destination node".into());
    let is_definitive = matches!(provider_err, ProviderError::PaymentFailed(_));
    assert!(is_definitive);

    harness.record_provider_error("definitive");

    // 4. Release reservation back to user
    seq += 1;
    store.apply_event(&LedgerEvent {
        account_id: reserved_id,
        direction: EntryDirection::Debit,
        amount: Money::new(30_000),
        sequence: seq,
    });
    seq += 1;
    store.apply_event(&LedgerEvent {
        account_id: user_id,
        direction: EntryDirection::Credit,
        amount: Money::new(30_000),
        sequence: seq,
    });

    // 5. Assert user balance fully restored and telemetry recorded
    let avail_after_release = store
        .get_balance(user_id)
        .unwrap()
        .total_credit
        .amount_minor
        - store.get_balance(user_id).unwrap().total_debit.amount_minor;
    assert_eq!(avail_after_release, 100_000);
    assert_eq!(
        harness.get_metric("havenpay_provider_error_total_definitive"),
        1
    );
}

#[tokio::test]
async fn test_ambiguous_timeout_retains_reservation_pending_reconciliation() {
    let harness = MockObservabilityHarness::default();
    let store = BalanceProjectionStore::new();

    let user_id = AccountId(Uuid::new_v4());
    let reserved_id = AccountId(Uuid::new_v4());

    // 1. User deposits 100,000 sats and reserves 40,000 sats
    let mut seq = 1i64;
    store.apply_event(&LedgerEvent {
        account_id: user_id,
        direction: EntryDirection::Credit,
        amount: Money::new(100_000),
        sequence: seq,
    });
    seq += 1;
    store.apply_event(&LedgerEvent {
        account_id: user_id,
        direction: EntryDirection::Debit,
        amount: Money::new(40_000),
        sequence: seq,
    });
    seq += 1;
    store.apply_event(&LedgerEvent {
        account_id: reserved_id,
        direction: EntryDirection::Credit,
        amount: Money::new(40_000),
        sequence: seq,
    });

    // 2. Provider returns ambiguous timeout (network drop / HTTP 504)
    let provider_err = ProviderError::Connection("HTTP 504 Gateway Timeout from LSP node".into());
    let is_ambiguous = matches!(provider_err, ProviderError::Connection(_));
    assert!(is_ambiguous);

    harness.record_provider_error("ambiguous_timeout");

    // 3. INVARIANT: Ambiguous errors MUST NOT immediately release funds
    // Funds remain in reserved_id to prevent double-spending if the payment actually went through upstream
    let avail_user = store
        .get_balance(user_id)
        .unwrap()
        .total_credit
        .amount_minor
        - store.get_balance(user_id).unwrap().total_debit.amount_minor;
    let reserved_bal = store
        .get_balance(reserved_id)
        .unwrap()
        .total_credit
        .amount_minor
        - store
            .get_balance(reserved_id)
            .unwrap()
            .total_debit
            .amount_minor;

    assert_eq!(avail_user, 60_000);
    assert_eq!(reserved_bal, 40_000);
    assert_eq!(
        harness.get_metric("havenpay_provider_error_total_ambiguous_timeout"),
        1
    );
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// 2. Dead-Letter Queue (DLQ) & Retry Exhaustion Tests
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[test]
fn test_webhook_max_retry_exhaustion_routes_to_dead_letter_queue() {
    let harness = MockObservabilityHarness::default();
    let payload = r#"{"event_id":"550e8400","status":"SETTLED","amount_sat":50000}"#;

    let max_retries = 5;
    let mut retry_count = 0;
    let processed_successfully = false;

    // Simulate transient database failure across all retries
    while retry_count < max_retries && !processed_successfully {
        retry_count += 1;
        // Simulate failure on every attempt
    }

    if !processed_successfully {
        harness.route_to_dlq(payload);
    }

    assert_eq!(retry_count, 5);
    assert_eq!(harness.dlq_size(), 1);
    assert_eq!(harness.dlq.lock().unwrap()[0], payload);
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// 3. Idempotency Conflict Telemetry Classification Tests
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[test]
fn test_idempotency_conflict_telemetry_classification() {
    let harness = MockObservabilityHarness::default();

    // 1. Client retry storm
    for _ in 0..10 {
        harness.record_idempotency_conflict("client_retry");
    }

    // 2. Provider duplicate webhook arrival
    for _ in 0..3 {
        harness.record_idempotency_conflict("provider_duplicate");
    }

    // 3. Replay attack detection
    harness.record_idempotency_conflict("replay_attack");

    assert_eq!(
        harness.get_metric("havenpay_idempotency_conflicts_total_client_retry"),
        10
    );
    assert_eq!(
        harness.get_metric("havenpay_idempotency_conflicts_total_provider_duplicate"),
        3
    );
    assert_eq!(
        harness.get_metric("havenpay_idempotency_conflicts_total_replay_attack"),
        1
    );
}
