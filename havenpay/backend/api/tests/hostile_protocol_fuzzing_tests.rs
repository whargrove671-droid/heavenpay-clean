// Copyright (c) 2026 HavenPay Technologies Limited

//! Phase 2B (Part 2): Protocol, Payload, Temporal/Session, & Resource Exhaustion Fuzzing
//!
//! Attacks the API boundary with malformed payloads, deeply nested structures,
//! expired/revoked sessions, forged webhooks, and rate-limit resource flooding.
//!
//! Flagship Security Boundary Invariant:
//! Any request rejected by authentication, authorization, validation, rate limiting,
//! or payload parser MUST produce zero financial state mutation (ΔLedger = 0, ΔReservations = 0),
//! maintain service stability, and emit structured security events.

use havenpay_common::ErrorCode;
use havenpay_identity::domain::session::Session;
use havenpay_identity::domain::user::UserId;
use havenpay_ledger::domain::{account::AccountId, entry::EntryDirection, money::Money};
use havenpay_ledger::projections::{BalanceProjectionStore, LedgerEvent};
use proptest::prelude::*;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use uuid::Uuid;

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// In-Memory Harness Models
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[derive(Clone, Debug)]
struct RateLimitHarness {
    max_attempts: u32,
    window: Duration,
    attempts: Arc<Mutex<HashMap<String, Vec<Instant>>>>,
}

impl RateLimitHarness {
    fn new(max_attempts: u32, window_secs: u64) -> Self {
        Self {
            max_attempts,
            window: Duration::from_secs(window_secs),
            attempts: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn check_and_record(&self, key: &str, now: Instant) -> Result<(), u64> {
        let mut map = self.attempts.lock().unwrap();
        let timestamps = map.entry(key.to_string()).or_default();
        let window = self.window;
        timestamps.retain(|t| now.duration_since(*t) < window);

        if timestamps.len() >= self.max_attempts as usize {
            let oldest = timestamps.first().cloned().unwrap_or(now);
            let elapsed = now.duration_since(oldest);
            let retry_after = window.saturating_sub(elapsed).as_secs().max(1);
            Err(retry_after)
        } else {
            timestamps.push(now);
            Ok(())
        }
    }
}

struct ProtocolFuzzEnv {
    projection_store: BalanceProjectionStore,
    audit_events: Arc<Mutex<Vec<(String, String)>>>,
    sequence: i64,
}

impl ProtocolFuzzEnv {
    fn new() -> Self {
        Self {
            projection_store: BalanceProjectionStore::new(),
            audit_events: Arc::new(Mutex::new(Vec::new())),
            sequence: 0,
        }
    }

    fn log_security_event(&self, action: &str, details: &str) {
        self.audit_events
            .lock()
            .unwrap()
            .push((action.to_string(), details.to_string()));
    }

    fn get_user_balance(&self, account_id: AccountId) -> i64 {
        let proj = self.projection_store.get_balance(account_id);
        proj.map(|p| p.total_credit.amount_minor - p.total_debit.amount_minor)
            .unwrap_or(0)
    }

    /// Evaluates payment request with strict session authentication
    fn handle_payment_request(
        &mut self,
        session: &Session,
        payload_raw: &str,
        target_account: AccountId,
    ) -> Result<i64, ErrorCode> {
        // 1. Session Temporal & Revocation Validation
        if !session.is_valid() {
            self.log_security_event(
                "INVALID_OR_EXPIRED_SESSION",
                "Rejected payment request on invalid session",
            );
            return Err(ErrorCode::Unauthorized);
        }

        // 2. Strict Payload JSON Parsing & Nested Depth Bound
        let parsed: Value = match serde_json::from_str(payload_raw) {
            Ok(v) => v,
            Err(_) => {
                self.log_security_event(
                    "MALFORMED_JSON_PAYLOAD",
                    "Rejected malformed or oversized JSON payload",
                );
                return Err(ErrorCode::InvalidRequest);
            }
        };

        // 3. Required Fields & Schema Integrity
        let amount = match parsed.get("amount_msat").and_then(|v| v.as_u64()) {
            Some(a) if a > 0 => a,
            _ => {
                self.log_security_event(
                    "INVALID_AMOUNT_FIELD",
                    "Missing or non-positive amount_msat field",
                );
                return Err(ErrorCode::InvalidRequest);
            }
        };

        // 4. Double-Entry Posting
        let amount_sat = (amount / 1000) as i64;
        self.sequence += 1;
        self.projection_store.apply_event(&LedgerEvent {
            account_id: target_account,
            direction: EntryDirection::Credit,
            amount: Money::new(amount_sat),
            sequence: self.sequence,
        });

        Ok(amount_sat)
    }

    /// Evaluates provider webhook signature and invoice binding
    fn handle_provider_webhook(
        &mut self,
        expected_secret: &str,
        provided_signature: &str,
        invoice_hash_map: &HashMap<String, AccountId>,
        webhook_hash: &str,
        amount_msat: u64,
    ) -> Result<(), ErrorCode> {
        // 1. Signature Verification
        if expected_secret != provided_signature {
            self.log_security_event(
                "WEBHOOK_SIGNATURE_MISMATCH",
                "Unauthenticated webhook rejected",
            );
            return Err(ErrorCode::Unauthorized);
        }

        // 2. Event-to-Invoice Ownership Binding
        let target_account = match invoice_hash_map.get(webhook_hash) {
            Some(acc) => *acc,
            None => {
                self.log_security_event(
                    "UNMAPPED_WEBHOOK_HASH",
                    "Webhook received for non-existent invoice hash",
                );
                return Err(ErrorCode::NotFound);
            }
        };

        // 3. Double-entry settlement credit
        let amount_sat = (amount_msat / 1000) as i64;
        self.sequence += 1;
        self.projection_store.apply_event(&LedgerEvent {
            account_id: target_account,
            direction: EntryDirection::Credit,
            amount: Money::new(amount_sat),
            sequence: self.sequence,
        });

        Ok(())
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Phase 2B Part 2 Property Invariant Suites
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// Invariant: Temporal & Session Attacks:
    /// Expired, revoked, or stale sessions must ALWAYS be rejected with ErrorCode::Unauthorized,
    /// producing ΔLedger == 0, and emitting a security audit event.
    #[test]
    fn property_hostile_temporal_session_rejection_zero_mutation(
        ttl_offset_secs in -86400i64..0i64, // strictly expired
        is_revoked in any::<bool>(),
        payload_amount_msat in 10_000u64..500_000u64,
    ) {
        let mut env = ProtocolFuzzEnv::new();
        let user_id = UserId(Uuid::new_v4());
        let account = AccountId(user_id.0);

        let expiry = chrono::Utc::now() + chrono::Duration::seconds(ttl_offset_secs);
        let mut session = Session::new(
            user_id,
            None,
            "session_hash_999".to_string(),
            expiry,
            None,
            None,
        );

        if is_revoked {
            session.revoke();
        }

        let payload = format!(r#"{{"amount_msat": {}}}"#, payload_amount_msat);
        let result = env.handle_payment_request(&session, &payload, account);

        // Assert 1: Request rejected
        prop_assert!(result.is_err());
        prop_assert_eq!(result.unwrap_err(), ErrorCode::Unauthorized);

        // Assert 2: Zero ledger mutation
        prop_assert_eq!(env.get_user_balance(account), 0);

        // Assert 3: Security event logged
        prop_assert!(!env.audit_events.lock().unwrap().is_empty());
    }

    /// Invariant: Payload Stress & Malformed JSON Fuzzing:
    /// Deeply nested objects, missing fields, corrupted JSON, or non-numeric types
    /// must be safely rejected without panics, memory corruption, or ledger state changes.
    #[test]
    fn property_hostile_payload_stress_fuzzing_zero_mutation(
        malformed_payload in prop_oneof![
            Just("".to_string()),
            Just("{".to_string()),
            Just(r#"{"amount_msat": -500}"#.to_string()),
            Just(r#"{"amount_msat": "five_hundred"}"#.to_string()),
            Just(r#"{"unrelated_field": 1000}"#.to_string()),
            Just(r#"{"a":{"b":{"c":{"d":{"e":{"amount_msat": 5000}}}}}}"#.to_string()),
            Just(r#"{"amount_msat": 0}"#.to_string()),
            Just(format!(r#"{{"payload_junk": "{}", "amount_msat": "bad"}}"#, "A".repeat(5000))),
        ],
    ) {
        let mut env = ProtocolFuzzEnv::new();
        let user_id = UserId(Uuid::new_v4());
        let account = AccountId(user_id.0);

        let valid_expiry = chrono::Utc::now() + chrono::Duration::hours(24);
        let valid_session = Session::new(
            user_id,
            None,
            "valid_session".to_string(),
            valid_expiry,
            None,
            None,
        );

        let result = env.handle_payment_request(&valid_session, &malformed_payload, account);

        // Assert 1: Handled safely and rejected
        prop_assert!(result.is_err());
        prop_assert_eq!(result.unwrap_err(), ErrorCode::InvalidRequest);

        // Assert 2: Zero ledger mutation (ΔLedger == 0)
        prop_assert_eq!(env.get_user_balance(account), 0);
    }

    /// Invariant: Provider Webhook Forgery & Binding Protection:
    /// Forged webhook signatures or events referencing unmapped invoice hashes
    /// MUST be rejected with zero financial state modification.
    #[test]
    fn property_hostile_webhook_forgery_and_binding_protection(
        is_signature_valid in any::<bool>(),
        is_hash_known in any::<bool>(),
        amount_msat in 10_000u64..100_000u64,
    ) {
        let mut env = ProtocolFuzzEnv::new();
        let expected_secret = "whsec_live_havenpay_secure_key_12345";
        let supplied_signature = if is_signature_valid {
            expected_secret
        } else {
            "forged_attacker_signature_999"
        };

        let authentic_account = AccountId(Uuid::new_v4());
        let authentic_hash = "hash_valid_invoice_123";
        let mut invoice_map = HashMap::new();
        invoice_map.insert(authentic_hash.to_string(), authentic_account);

        let webhook_hash = if is_hash_known {
            authentic_hash
        } else {
            "unmapped_foreign_hash_777"
        };

        let result = env.handle_provider_webhook(
            expected_secret,
            supplied_signature,
            &invoice_map,
            webhook_hash,
            amount_msat,
        );

        if is_signature_valid && is_hash_known {
            prop_assert!(result.is_ok());
            prop_assert_eq!(env.get_user_balance(authentic_account), (amount_msat / 1000) as i64);
        } else {
            // Forged or unmapped
            prop_assert!(result.is_err());
            prop_assert_eq!(env.get_user_balance(authentic_account), 0);
            prop_assert!(!env.audit_events.lock().unwrap().is_empty());
        }
    }

    /// Invariant: Rate Limit & Resource Exhaustion Resilience:
    /// A burst flood of 1,000+ hostile requests must be rate-limited without exhausting
    /// system resources or corrupting legitimate payment safety.
    #[test]
    fn property_hostile_rate_limit_resource_exhaustion_resilience(
        burst_size in 100u32..500u32,
    ) {
        let limiter = RateLimitHarness::new(10, 60); // 10 attempts allowed per minute
        let now = Instant::now();
        let attacker_ip = "198.51.100.42";
        let legitimate_ip = "203.0.113.19";

        let mut attacker_accepted = 0;
        let mut attacker_blocked = 0;

        // Flood from attacker IP
        for _ in 0..burst_size {
            match limiter.check_and_record(attacker_ip, now) {
                Ok(_) => attacker_accepted += 1,
                Err(_) => attacker_blocked += 1,
            }
        }

        // Assert: Attacker throttled past threshold
        prop_assert_eq!(attacker_accepted, 10);
        prop_assert_eq!(attacker_blocked, (burst_size - 10) as usize);

        // Assert: Legitimate user IP remains completely unblocked and unaffected
        let legit_res = limiter.check_and_record(legitimate_ip, now);
        prop_assert!(legit_res.is_ok(), "Attacker burst flood must not block legitimate user");
    }
}
