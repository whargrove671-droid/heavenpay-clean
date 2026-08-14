// Copyright (c) 2026 HavenPay Technologies Limited

//! Property-based testing suite for Treasury domain and fee policy rules.
//!
//! Validates mathematical invariants of fee calculation, policy matching,
//! and multi-signature threshold state transitions across randomized inputs.

use havenpay_treasury::domain::approval::{ApprovalRequest, ApprovalStatus};
use havenpay_treasury::domain::policy::PolicyRule;
use proptest::prelude::*;
use uuid::Uuid;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// Invariant: Fee calculated for any valid basis point (0 to 10,000 bps = 0% to 100%)
    /// must never exceed the transaction principal amount: `0 <= fee <= amount`.
    #[test]
    fn property_fee_never_exceeds_principal(
        amount_msat in 0u64..1_000_000_000_000u64,
        fee_bps in 0u32..=10_000u32,
    ) {
        let rule = PolicyRule::new(
            "Dynamic Rule".to_string(),
            0,
            None,
            fee_bps,
            false,
        );

        let fee = rule.calculate_fee_msat(amount_msat);
        prop_assert!(fee <= amount_msat, "Fee {} exceeded principal {}", fee, amount_msat);

        let net_amount = amount_msat - fee;
        prop_assert_eq!(fee + net_amount, amount_msat, "Sum of fee and net must equal principal");
    }

    /// Invariant: Standard HavenPay 1% fee (100 bps) on exact 100 multiples is exactly `amount / 100`.
    #[test]
    fn property_one_percent_exact_fee_invariant(
        multiplier in 0u64..10_000_000u64,
    ) {
        let amount_msat = multiplier * 100;
        let rule = PolicyRule::new(
            "Standard 1% Policy".to_string(),
            0,
            None,
            100, // 1.00%
            false,
        );

        let fee = rule.calculate_fee_msat(amount_msat);
        let expected = amount_msat / 100;
        prop_assert_eq!(fee, expected, "1% fee on {} should be {}", amount_msat, expected);
    }

    /// Invariant: Fee calculation is monotonically non-decreasing with respect to amount.
    /// If amount_a <= amount_b, then fee(amount_a) <= fee(amount_b).
    #[test]
    fn property_fee_monotonicity(
        amount_a in 0u64..500_000_000u64,
        diff in 0u64..500_000_000u64,
        fee_bps in 0u32..=10_000u32,
    ) {
        let amount_b = amount_a + diff;
        let rule = PolicyRule::new(
            "Monotonicity Rule".to_string(),
            0,
            None,
            fee_bps,
            false,
        );

        let fee_a = rule.calculate_fee_msat(amount_a);
        let fee_b = rule.calculate_fee_msat(amount_b);

        prop_assert!(fee_a <= fee_b, "fee({}) = {} should be <= fee({}) = {}", amount_a, fee_a, amount_b, fee_b);
    }

    /// Invariant: Policy matching accurately partitions the range `[min_amount, max_amount]`.
    #[test]
    fn property_policy_matching_range_invariant(
        min_amount in 100_000u64..1_000_000u64,
        range_span in 100_000u64..5_000_000u64,
        test_amount in 0u64..10_000_000u64,
    ) {
        let max_amount = min_amount + range_span;
        let bounded_rule = PolicyRule::new(
            "Bounded Rule".to_string(),
            min_amount,
            Some(max_amount),
            100,
            false,
        );

        let matches_bounded = bounded_rule.matches(test_amount);
        if test_amount >= min_amount && test_amount <= max_amount {
            prop_assert!(matches_bounded, "Amount {} within [{}, {}] should match", test_amount, min_amount, max_amount);
        } else {
            prop_assert!(!matches_bounded, "Amount {} outside [{}, {}] should not match", test_amount, min_amount, max_amount);
        }

        let unbounded_rule = PolicyRule::new(
            "Unbounded Rule".to_string(),
            min_amount,
            None,
            100,
            false,
        );

        let matches_unbounded = unbounded_rule.matches(test_amount);
        if test_amount >= min_amount {
            prop_assert!(matches_unbounded, "Amount {} >= min {} should match unbounded", test_amount, min_amount);
        } else {
            prop_assert!(!matches_unbounded, "Amount {} < min {} should not match unbounded", test_amount, min_amount);
        }
    }

    /// Invariant: Approval request creation initializes in Pending state with 0 approvals.
    #[test]
    fn property_approval_request_initial_invariants(
        required_approvals in 1u32..10u32,
        ttl_hours in 1i64..720i64,
        amount in 1u64..100_000_000u64,
    ) {
        let requester_id = Uuid::new_v4();
        let payload = serde_json::json!({ "amount": amount });
        let req = ApprovalRequest::new(
            requester_id,
            "LARGE_WITHDRAWAL".to_string(),
            payload,
            required_approvals,
            ttl_hours,
        );

        prop_assert_eq!(req.status, ApprovalStatus::Pending);
        prop_assert_eq!(req.current_approvals, 0);
        prop_assert_eq!(req.required_approvals, required_approvals);
        prop_assert_eq!(req.requester_id, requester_id);
        prop_assert!(req.expires_at > req.created_at);
    }
}
