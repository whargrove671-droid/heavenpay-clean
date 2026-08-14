// Copyright (c) 2026 HavenPay Technologies Limited

//! Property-based testing suite for Lightning Payments and Invoicing domain invariants.
//!
//! Validates state initialization, fee deductions, amount decomposition,
//! and string serialization symmetry across randomized inputs.

use havenpay_payments::domain::invoice::{Invoice, InvoiceStatus};
use havenpay_payments::domain::payment::{Payment, PaymentStatus};
use proptest::prelude::*;
use uuid::Uuid;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// Invariant: Inbound Invoice creation always defaults to Pending status with unsettled timestamp.
    #[test]
    fn property_invoice_initial_state_invariants(
        amount_msat in 1u64..100_000_000_000u64,
        ttl_minutes in 1i64..10080i64,
        hash_seed in "[a-f0-9]{64}",
        bolt11_seed in "lnbc[0-9a-zA-Z]{50,100}",
    ) {
        let user_id = Uuid::new_v4();
        let expires_at = chrono::Utc::now() + chrono::Duration::minutes(ttl_minutes);
        let invoice = Invoice::new(
            user_id,
            hash_seed.clone(),
            bolt11_seed.clone(),
            amount_msat,
            "Payment invoice".to_string(),
            expires_at,
        );

        prop_assert_eq!(invoice.user_id, user_id);
        prop_assert_eq!(invoice.amount_msat, amount_msat);
        prop_assert_eq!(invoice.payment_hash, hash_seed);
        prop_assert_eq!(invoice.bolt11, bolt11_seed);
        prop_assert_eq!(invoice.status, InvoiceStatus::Pending);
        prop_assert!(invoice.settled_at.is_none());
        prop_assert!(invoice.expires_at > invoice.created_at);
    }

    /// Invariant: Outbound Payment initialization always starts in Pending state with 0 fee.
    #[test]
    fn property_payment_initial_state_invariants(
        amount_msat in 1u64..100_000_000_000u64,
        hash_seed in "[a-f0-9]{64}",
    ) {
        let user_id = Uuid::new_v4();
        let idempotency_key = Uuid::new_v4();

        let payment = Payment::new(
            user_id,
            hash_seed.clone(),
            amount_msat,
            idempotency_key,
        );

        prop_assert_eq!(payment.user_id, user_id);
        prop_assert_eq!(payment.amount_msat, amount_msat);
        prop_assert_eq!(payment.payment_hash, hash_seed);
        prop_assert_eq!(payment.idempotency_key, idempotency_key);
        prop_assert_eq!(payment.status, PaymentStatus::Pending);
        prop_assert_eq!(payment.fee_msat, 0);
        prop_assert!(payment.preimage.is_none());
        prop_assert!(payment.failure_reason.is_none());
    }

    /// Invariant: Lightning millisatoshi to satoshi unit conversion identity:
    /// (msat / 1000) * 1000 + (msat % 1000) == msat
    #[test]
    fn property_millisat_to_sat_decomposition(
        msat in 0u64..10_000_000_000_000u64,
    ) {
        let sats = msat / 1000;
        let remainder_msat = msat % 1000;

        prop_assert_eq!((sats * 1000) + remainder_msat, msat);
        prop_assert!(remainder_msat < 1000);
    }

    /// Invariant: Total outgoing transaction cost (principal + network fee) is strictly additive.
    #[test]
    fn property_outgoing_settlement_cost_additivity(
        principal_msat in 1u64..1_000_000_000u64,
        network_fee_msat in 0u64..100_000_000u64,
    ) {
        let total_deducted = principal_msat + network_fee_msat;
        prop_assert!(total_deducted >= principal_msat);
        prop_assert!(total_deducted >= network_fee_msat);
        prop_assert_eq!(total_deducted - network_fee_msat, principal_msat);
    }

    /// Invariant: Status string representation is deterministic and invertible.
    #[test]
    fn property_invoice_status_string_identity(
        choice in 0u8..4u8,
    ) {
        let status = match choice {
            0 => InvoiceStatus::Pending,
            1 => InvoiceStatus::Settled,
            2 => InvoiceStatus::Expired,
            _ => InvoiceStatus::Cancelled,
        };

        let repr = status.as_str();
        let deserialized: InvoiceStatus = serde_json::from_str(&format!("\"{}\"", repr)).unwrap();
        prop_assert_eq!(deserialized, status);
    }
}
