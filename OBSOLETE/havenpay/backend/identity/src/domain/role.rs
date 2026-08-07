//! RBAC roles and permission checks.
//!
//! HavenPay uses a simple, flat role model. Every authenticated user has at
//! least the `User` role. Elevated roles (`Admin`, `Compliance`) are assigned
//! by an administrator. Permissions are checked by the service layer, never
//! by HTTP handlers directly.

use serde::{Deserialize, Serialize};

/// RBAC roles. Stored as a JSON array in the `users.roles` column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Standard authenticated user. Can manage their own account and make payments.
    User,
    /// Internal administrator. Can view all accounts and manage user status.
    Admin,
    /// Compliance officer. Can view audit logs and download reports.
    Compliance,
    /// Read-only service account. Used for internal service-to-service calls.
    ServiceAccount,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Admin => "admin",
            Self::Compliance => "compliance",
            Self::ServiceAccount => "service_account",
        }
    }
}

impl std::fmt::Display for Role {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// A named permission within the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Permission {
    // Account management
    ReadOwnProfile,
    UpdateOwnProfile,

    // Payments
    CreatePayment,
    ReadOwnPayments,

    // Administration
    ReadAllUsers,
    UpdateUserStatus,

    // Compliance
    ReadAuditLogs,
    ExportReports,
}

impl Role {
    /// Returns the set of permissions granted to this role.
    ///
    /// This is the single source of truth for RBAC decisions in the service
    /// layer. Add new permissions here as features are introduced.
    pub fn permissions(self) -> &'static [Permission] {
        use Permission::*;
        match self {
            Self::User => &[
                ReadOwnProfile,
                UpdateOwnProfile,
                CreatePayment,
                ReadOwnPayments,
            ],
            Self::Admin => &[
                ReadOwnProfile,
                UpdateOwnProfile,
                CreatePayment,
                ReadOwnPayments,
                ReadAllUsers,
                UpdateUserStatus,
            ],
            Self::Compliance => &[
                ReadOwnProfile,
                ReadAllUsers,
                ReadAuditLogs,
                ExportReports,
            ],
            Self::ServiceAccount => &[],
        }
    }

    /// Returns true if this role grants the given permission.
    pub fn has_permission(self, permission: Permission) -> bool {
        self.permissions().contains(&permission)
    }
}

/// Check whether a set of roles collectively grants a permission.
pub fn has_permission(roles: &[Role], permission: Permission) -> bool {
    roles.iter().any(|r| r.has_permission(permission))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_can_create_payment() {
        assert!(Role::User.has_permission(Permission::CreatePayment));
    }

    #[test]
    fn user_cannot_read_all_users() {
        assert!(!Role::User.has_permission(Permission::ReadAllUsers));
    }

    #[test]
    fn admin_can_read_all_users() {
        assert!(Role::Admin.has_permission(Permission::ReadAllUsers));
    }

    #[test]
    fn compliance_can_read_audit_logs() {
        assert!(Role::Compliance.has_permission(Permission::ReadAuditLogs));
    }

    #[test]
    fn compliance_cannot_create_payment() {
        assert!(!Role::Compliance.has_permission(Permission::CreatePayment));
    }

    #[test]
    fn has_permission_checks_any_role() {
        let roles = vec![Role::User];
        assert!(has_permission(&roles, Permission::ReadOwnProfile));
        assert!(!has_permission(&roles, Permission::ReadAuditLogs));

        let elevated = vec![Role::User, Role::Compliance];
        assert!(has_permission(&elevated, Permission::ReadAuditLogs));
    }

    #[test]
    fn role_display() {
        assert_eq!(Role::User.to_string(), "user");
        assert_eq!(Role::Admin.to_string(), "admin");
        assert_eq!(Role::Compliance.to_string(), "compliance");
    }
}
