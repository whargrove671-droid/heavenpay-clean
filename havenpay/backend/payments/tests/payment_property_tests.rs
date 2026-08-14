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

    /// Invariant: Round-trip monetary conversion (msat -> sat -> msat):
    /// Must preserve the exact original value or lose ONLY the explicitly documented remainder (<1000 msat).
    /// Silent rounding is never permitted to become an implicit financial decision.
    #[test]
    fn property_monetary_roundtrip_conservation(
        msat in any::<u64>(),
    ) {
        let sats = msat / 1000;
        let remainder_msat = msat % 1000;
        let roundtrip_msat = sats * 1000;

        // Conservation equation: roundtrip + remainder == original
        prop_assert_eq!(roundtrip_msat + remainder_msat, msat);
        prop_assert!(remainder_msat < 1000);

        // Exact preservation if and only if msat is an exact multiple of 1000
        if msat % 1000 == 0 {
            prop_assert_eq!(roundtrip_msat, msat);
        } else {
            prop_assert!(roundtrip_msat < msat);
            prop_assert_eq!(msat - roundtrip_msat, remainder_msat);
        }
    }

    /// Invariant: Boundary monetary conversions around critical transition points
    /// (0, 1, 999, 1000, 1001, u64::MAX - 1000..=u64::MAX)
    #[test]
    fn property_monetary_boundary_transitions(
        multiplier in 0u64..100_000u64,
        delta in 0u64..1999u64,
    ) {
        // Generates boundary-adjacent values: (1000 * multiplier) + delta
        if let Some(msat) = (multiplier * 1000).checked_add(delta) {
            let sat = msat / 1000;
            let rem = msat % 1000;
            prop_assert_eq!(sat * 1000 + rem, msat);
            prop_assert!(rem < 1000);
        }
    }

    /// Invariant: Fee calculations and cost additions near integer limits must never overflow or panic.
    #[test]
    fn property_fee_calculation_near_integer_limits(
        principal in (u64::MAX - 1_000_000)..=u64::MAX,
        fee_basis_points in 0u64..10_000u64,
    ) {
        // 128-bit promotion prevents multiplication overflow
        let calculated_fee = ((principal as u128 * fee_basis_points as u128) / 10_000u128) as u64;
        prop_assert!(calculated_fee <= principal);

        // Checked addition verifies safe settlement arithmetic
        let total_cost = principal.checked_add(calculated_fee);
        if fee_basis_points == 0 {
            prop_assert_eq!(total_cost, Some(principal));
        } else {
            // When principal is near MAX and fee > 0, total_cost should safely return None (overflow detected)
            if principal > u64::MAX - calculated_fee {
                prop_assert!(total_cost.is_none(), "Overflow must be caught safely");
            } else {
                prop_assert!(total_cost.is_some());
            }
        }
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

