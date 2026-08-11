// Copyright (c) 2026 HavenPay Technologies Limited

//! User aggregate.
//!
//! A `User` represents a pseudonymous account on HavenPay. There is no
//! email address or phone number — identity is established entirely through
//! registered WebAuthn credentials (passkeys). Users may choose a display
//! name at registration, but it is not unique and not used for authentication.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::role::Role;

/// Unique identifier for a user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(transparent)]
pub struct UserId(pub Uuid);

impl UserId {
    /// Generate a new random user ID.
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for UserId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for UserId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Lifecycle status of a user account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserStatus {
    /// Account created but not yet fully registered (no confirmed credential).
    Pending,
    /// Account in good standing.
    Active,
    /// Account temporarily disabled by an administrator.
    Suspended,
    /// Account soft-deleted; data retained for compliance.
    Deleted,
}

impl UserStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Active => "active",
            Self::Suspended => "suspended",
            Self::Deleted => "deleted",
        }
    }

    pub fn is_active(self) -> bool {
        self == Self::Active
    }
}

impl std::fmt::Display for UserStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// The User aggregate — the root identity entity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: UserId,
    /// Optional pseudonymous display name (not used for authentication).
    pub display_name: Option<String>,
    pub status: UserStatus,
    pub roles: Vec<Role>,
    /// Optional secondary factor identifier. `None` = passkey-only.
    pub mfa_method: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl User {
    /// Create a new user in the `Pending` state.
    ///
    /// The user will be promoted to `Active` once the first WebAuthn
    /// registration ceremony completes successfully.
    pub fn new(display_name: Option<String>) -> Self {
        let now = Utc::now();
        Self {
            id: UserId::new(),
            display_name,
            status: UserStatus::Pending,
            roles: vec![Role::User],
            mfa_method: None,
            created_at: now,
            updated_at: now,
        }
    }

    /// Promote a pending user to active status.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the user is not in `Pending` state.
    pub fn activate(&mut self) -> Result<(), UserError> {
        if self.status != UserStatus::Pending {
            return Err(UserError::InvalidTransition {
                from: self.status,
                to: UserStatus::Active,
            });
        }
        self.status = UserStatus::Active;
        self.updated_at = Utc::now();
        Ok(())
    }

    /// Suspend the user's account.
    pub fn suspend(&mut self) -> Result<(), UserError> {
        if matches!(self.status, UserStatus::Deleted | UserStatus::Suspended) {
            return Err(UserError::InvalidTransition {
                from: self.status,
                to: UserStatus::Suspended,
            });
        }
        self.status = UserStatus::Suspended;
        self.updated_at = Utc::now();
        Ok(())
    }

    /// Check whether the user may perform authenticated actions.
    pub fn can_authenticate(&self) -> bool {
        self.status.is_active()
    }

    /// Check whether the user holds a specific role.
    pub fn has_role(&self, role: Role) -> bool {
        self.roles.contains(&role)
    }
}

/// Domain errors for user state transitions.
#[derive(Debug, thiserror::Error)]
pub enum UserError {
    #[error("invalid status transition from {from} to {to}")]
    InvalidTransition { from: UserStatus, to: UserStatus },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_user_is_pending_with_user_role() {
        let user = User::new(Some("alice".to_string()));
        assert_eq!(user.status, UserStatus::Pending);
        assert!(user.has_role(Role::User));
        assert!(!user.can_authenticate());
    }

    #[test]
    fn activate_pending_user_succeeds() {
        let mut user = User::new(Some("alice".to_string()));
        user.activate().expect("should activate");
        assert_eq!(user.status, UserStatus::Active);
        assert!(user.can_authenticate());
    }

    #[test]
    fn activate_active_user_fails() {
        let mut user = User::new(None);
        user.activate().unwrap();
        assert!(user.activate().is_err());
    }

    #[test]
    fn suspend_active_user() {
        let mut user = User::new(None);
        user.activate().unwrap();
        user.suspend().expect("should suspend");
        assert_eq!(user.status, UserStatus::Suspended);
        assert!(!user.can_authenticate());
    }

    #[test]
    fn display_name_is_optional() {
        let user = User::new(None);
        assert!(user.display_name.is_none());
    }

    #[test]
    fn user_status_display() {
        assert_eq!(UserStatus::Active.to_string(), "active");
        assert_eq!(UserStatus::Pending.to_string(), "pending");
        assert_eq!(UserStatus::Suspended.to_string(), "suspended");
        assert_eq!(UserStatus::Deleted.to_string(), "deleted");
    }
}
