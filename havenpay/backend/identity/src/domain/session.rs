// Copyright (c) 2026 HavenPay Technologies Limited

//! Session domain type.
//!
//! A `Session` represents a server-side authenticated session. Sessions are
//! created after a successful WebAuthn assertion and expire after a
//! configurable TTL. They may be revoked at any time (logout).
//!
//! Sessions carry an opaque bearer token. Only a SHA-256 hash of the token
//! is stored in the database — the raw token is sent to the client once and
//! never persisted.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{device::DeviceId, user::UserId};

/// Unique identifier for a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(transparent)]
pub struct SessionId(pub Uuid);

impl SessionId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for SessionId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for SessionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A server-side session record.
///
/// The raw bearer token is **not** stored here — only its hash. The token
/// itself is returned to the client at creation time only.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: SessionId,
    pub user_id: UserId,
    /// The device that authenticated to create this session.
    pub device_id: Option<DeviceId>,
    /// SHA-256 hash of the opaque bearer token (hex-encoded).
    pub token_hash: String,
    /// When the session expires. Handlers must reject expired sessions even
    /// if `revoked` is false.
    pub expires_at: DateTime<Utc>,
    /// Whether the session has been explicitly revoked (e.g. logout).
    pub revoked: bool,
    /// Client IP address at session creation.
    pub ip_address: Option<String>,
    /// User-Agent string at session creation.
    pub user_agent: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl Session {
    /// Create a new session.
    ///
    /// `token_hash` should be the hex-encoded SHA-256 of the raw bearer token.
    pub fn new(
        user_id: UserId,
        device_id: Option<DeviceId>,
        token_hash: String,
        expires_at: DateTime<Utc>,
        ip_address: Option<String>,
        user_agent: Option<String>,
    ) -> Self {
        Self {
            id: SessionId::new(),
            user_id,
            device_id,
            token_hash,
            expires_at,
            revoked: false,
            ip_address,
            user_agent,
            created_at: Utc::now(),
        }
    }

    /// Returns true if the session is currently valid (not expired, not revoked).
    pub fn is_valid(&self) -> bool {
        !self.revoked && self.expires_at > Utc::now()
    }

    /// Mark the session as revoked.
    pub fn revoke(&mut self) {
        self.revoked = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn make_session(expires_at: DateTime<Utc>) -> Session {
        Session::new(
            UserId(Uuid::new_v4()),
            None,
            "deadbeef".to_string(),
            expires_at,
            None,
            None,
        )
    }

    #[test]
    fn valid_session_is_valid() {
        let session = make_session(Utc::now() + Duration::hours(1));
        assert!(session.is_valid());
    }

    #[test]
    fn expired_session_is_invalid() {
        let session = make_session(Utc::now() - Duration::seconds(1));
        assert!(!session.is_valid());
    }

    #[test]
    fn revoked_session_is_invalid() {
        let mut session = make_session(Utc::now() + Duration::hours(1));
        session.revoke();
        assert!(!session.is_valid());
    }
}
