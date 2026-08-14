// Copyright (c) 2026 HavenPay Technologies Limited

//! Property-based testing suite for HavenPay Common abstractions and domain primitives.
//!
//! Validates ErrorCode mappings, Event metadata lineage, and serialization symmetry.

use chrono::Utc;
use havenpay_common::events::{DomainEvent, EventEnvelope, EventMetadata};
use havenpay_common::idempotency::IdempotencyRecord;
use havenpay_common::ErrorCode;
use proptest::prelude::*;
use uuid::Uuid;

const ALL_ERROR_CODES: &[ErrorCode] = &[
    ErrorCode::InvalidRequest,
    ErrorCode::Unauthorized,
    ErrorCode::Forbidden,
    ErrorCode::NotFound,
    ErrorCode::Conflict,
    ErrorCode::RateLimited,
    ErrorCode::InternalError,
    ErrorCode::ServiceUnavailable,
    ErrorCode::InsufficientFunds,
];

fn error_code_strategy() -> impl Strategy<Value = ErrorCode> {
    prop_oneof![
        Just(ErrorCode::InvalidRequest),
        Just(ErrorCode::Unauthorized),
        Just(ErrorCode::Forbidden),
        Just(ErrorCode::NotFound),
        Just(ErrorCode::Conflict),
        Just(ErrorCode::RateLimited),
        Just(ErrorCode::InternalError),
        Just(ErrorCode::ServiceUnavailable),
        Just(ErrorCode::InsufficientFunds),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// Invariant: All ErrorCode mappings map to valid HTTP client/server error codes in [400, 599].
    #[test]
    fn property_error_code_http_status_in_bounds(
        code in error_code_strategy(),
    ) {
        let status = code.http_status();
        prop_assert!(status >= 400 && status <= 599, "HTTP status {} must be between 400 and 599", status);
    }

    /// Invariant: ErrorCode JSON serialization roundtrip produces the identical ErrorCode.
    #[test]
    fn property_error_code_serde_roundtrip(
        code in error_code_strategy(),
    ) {
        let json = serde_json::to_string(&code).unwrap();
        let deserialized: ErrorCode = serde_json::from_str(&json).unwrap();
        prop_assert_eq!(deserialized, code);
    }

    /// Invariant: Event metadata correlation enrichment preserves producer, schema version, and event ID.
    #[test]
    fn property_event_metadata_lineage_preservation(
        producer in "[a-z0-9-]{3,20}",
        schema_version in 1u32..100u32,
    ) {
        let meta = EventMetadata::new(producer.clone(), schema_version);
        let orig_id = meta.event_id;

        let corr_id = Uuid::new_v4();
        let cause_id = Some(Uuid::new_v4());
        let updated = meta.with_correlation(corr_id, cause_id);

        prop_assert_eq!(updated.event_id, orig_id);
        prop_assert_eq!(updated.producer, producer);
        prop_assert_eq!(updated.schema_version, schema_version);
        prop_assert_eq!(updated.correlation_id, corr_id);
        prop_assert_eq!(updated.causation_id, cause_id);
    }

    /// Invariant: IdempotencyRecord serialization roundtrip preserves key, method, path, and payload integrity.
    #[test]
    fn property_idempotency_record_serde_roundtrip(
        method in prop_oneof![Just("GET"), Just("POST"), Just("PUT"), Just("DELETE")],
        path in "/api/v[1-3]/[a-z]{3,10}",
        hash in "[a-f0-9]{64}",
        status_code in 200i16..599i16,
    ) {
        let key = Uuid::new_v4();
        let user_id = Some(Uuid::new_v4());
        let record = IdempotencyRecord {
            key,
            http_method: method.to_string(),
            request_path: path.clone(),
            request_hash: hash.clone(),
            user_id,
            status_code,
            response_headers: serde_json::json!({"content-type": "application/json"}),
            response_body: serde_json::json!({"status": "ok"}),
            created_at: Utc::now(),
            expires_at: Utc::now() + chrono::Duration::hours(24),
        };

        let json = serde_json::to_string(&record).unwrap();
        let deserialized: IdempotencyRecord = serde_json::from_str(&json).unwrap();

        prop_assert_eq!(deserialized.key, key);
        prop_assert_eq!(deserialized.http_method, method.to_string());
        prop_assert_eq!(deserialized.request_path, path);
        prop_assert_eq!(deserialized.request_hash, hash);
        prop_assert_eq!(deserialized.user_id, user_id);
        prop_assert_eq!(deserialized.status_code, status_code);
    }
}
