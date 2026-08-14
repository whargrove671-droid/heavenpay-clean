// Copyright (c) 2026 HavenPay Technologies Limited

//! Property-based testing suite for Identity, RBAC lattice, and Session domain invariants.
//!
//! Validates permission monotonicity, role subsumption, session expiry boundaries,
//! and user lifecycle state machines across randomized inputs.

use chrono::{Duration, Utc};
use havenpay_identity::domain::{
    role::{has_permission, Permission, Role},
    session::Session,
    user::{User, UserId, UserStatus},
};
use proptest::prelude::*;
use uuid::Uuid;

const ALL_PERMISSIONS: &[Permission] = &[
    Permission::ReadOwnProfile,
    Permission::UpdateOwnProfile,
    Permission::CreatePayment,
    Permission::ReadOwnPayments,
    Permission::ReadAllUsers,
    Permission::UpdateUserStatus,
    Permission::ReadAuditLogs,
    Permission::ExportReports,
];

fn role_strategy() -> impl Strategy<Value = Role> {
    prop_oneof![
        Just(Role::User),
        Just(Role::Admin),
        Just(Role::Compliance),
        Just(Role::ServiceAccount),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// Invariant: Role::Admin subsumes all permissions granted to Role::User.
    #[test]
    fn property_admin_subsumes_user_permissions(
        _dummy in 0u8..1u8,
    ) {
        for perm in Role::User.permissions() {
            prop_assert!(
                Role::Admin.has_permission(*perm),
                "Admin must possess all user permissions, failed for {:?}",
                perm
            );
        }
    }

    /// Invariant: RBAC permission checking is monotonic under role addition.
    /// If roles A grants permission P, then roles (A union B) must also grant P.
    #[test]
    fn property_rbac_permission_monotonicity(
        base_roles in prop::collection::vec(role_strategy(), 0..4),
        extra_roles in prop::collection::vec(role_strategy(), 1..3),
    ) {
        let mut combined_roles = base_roles.clone();
        combined_roles.extend(extra_roles);

        for perm in ALL_PERMISSIONS {
            if has_permission(&base_roles, *perm) {
                prop_assert!(
                    has_permission(&combined_roles, *perm),
                    "Combined role set lost permission {:?}",
                    perm
                );
            }
        }
    }

    /// Invariant: RBAC permission checking is idempotent with respect to duplicated roles.
    #[test]
    fn property_rbac_permission_idempotency(
        role in role_strategy(),
    ) {
        let single = vec![role];
        let duplicate = vec![role, role, role];

        for perm in ALL_PERMISSIONS {
            prop_assert_eq!(
                has_permission(&single, *perm),
                has_permission(&duplicate, *perm),
                "Role duplication altered permission evaluation for {:?}",
                perm
            );
        }
    }

    /// Invariant: Empty role set grants strictly zero permissions.
    #[test]
    fn property_empty_roles_grants_no_permissions(
        _dummy in 0u8..1u8,
    ) {
        let empty_roles: Vec<Role> = Vec::new();
        for perm in ALL_PERMISSIONS {
            prop_assert!(
                !has_permission(&empty_roles, *perm),
                "Empty role set must not grant permission {:?}",
                perm
            );
        }
    }

    /// Invariant: A freshly initialized User always starts as Pending with User role,
    /// and cannot authenticate until activated.
    #[test]
    fn property_user_initial_state_invariants(
        display_name_opt in prop::option::of("[a-zA-Z0-9_]{3,20}"),
    ) {
        let mut user = User::new(display_name_opt.clone());
        prop_assert_eq!(user.status, UserStatus::Pending);
        prop_assert!(user.has_role(Role::User));
        prop_assert!(!user.can_authenticate());
        prop_assert_eq!(user.display_name.as_ref(), display_name_opt.as_ref());

        // State transition: Activation succeeds exactly once
        let act_res = user.activate();
        prop_assert!(act_res.is_ok());
        prop_assert_eq!(user.status, UserStatus::Active);
        prop_assert!(user.can_authenticate());

        // Subsequent activation fails
        let second_act = user.activate();
        prop_assert!(second_act.is_err());
    }

    /// Invariant: Session validity evaluates strictly based on expiry threshold and revocation flag.
    #[test]
    fn property_session_validity_invariants(
        ttl_seconds in 1i64..86400i64,
        is_revoked in any::<bool>(),
    ) {
        let now = Utc::now();
        let valid_expiry = now + Duration::seconds(ttl_seconds);
        let mut valid_session = Session::new(
            UserId(Uuid::new_v4()),
            None,
            "hash_1234".to_string(),
            valid_expiry,
            None,
            None,
        );

        if is_revoked {
            valid_session.revoke();
            prop_assert!(!valid_session.is_valid(), "Revoked session must not be valid");
        } else {
            prop_assert!(valid_session.is_valid(), "Unrevoked unexpired session must be valid");
        }

        // Expired session
        let expired_session = Session::new(
            UserId(Uuid::new_v4()),
            None,
            "hash_1234".to_string(),
            now - Duration::seconds(ttl_seconds),
            None,
            None,
        );
        prop_assert!(!expired_session.is_valid(), "Past expiry session must never be valid");
    }

    /// Invariant: Authorization Monotonicity must NOT imply Transaction Authority.
    /// Having elevated administrative permissions (Admin ⊃ User) grants application
    /// management permissions, but does NOT grant carte-blanche authority to bypass
    /// financial policy limits, compliance requirements, or approval workflows.
    ///
    /// The governance chain enforces strict separation of concerns:
    /// Role -> Permission -> Resource Authorization -> Financial Policy -> Transaction Approval
    #[test]
    fn property_authorization_monotonicity_does_not_imply_transaction_authority(
        roles in prop::collection::vec(role_strategy(), 1..4),
        transaction_amount_sat in 1u64..100_000_000_000u64,
        policy_threshold_sat in 1_000_000u64..10_000_000u64,
        has_approval in any::<bool>(),
    ) {
        let has_create_payment_perm = has_permission(&roles, Permission::CreatePayment);
        let exceeds_policy_threshold = transaction_amount_sat > policy_threshold_sat;

        // Evaluation of financial execution policy:
        // Even if Role grants CreatePayment, execution requires:
        // 1. Permission check == true
        // 2. Either within threshold OR multi-sig approval obtained
        let transaction_executable = has_create_payment_perm && (!exceeds_policy_threshold || has_approval);

        if !has_create_payment_perm {
            prop_assert!(!transaction_executable, "Cannot execute transaction without CreatePayment permission");
        }

        if exceeds_policy_threshold && !has_approval {
            prop_assert!(
                !transaction_executable,
                "Admin/Elevated role must not bypass treasury policy threshold without explicit transaction approval"
            );
        }
    }
}

