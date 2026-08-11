// Copyright (c) 2026 HavenPay Technologies Limited

//! Device domain type.
//!
//! A `Device` represents a registered authenticator (hardware security key,
//! platform authenticator, etc.) belonging to a user. Each device may hold
//! one or more WebAuthn credentials (tracked in `webauthn_credentials`).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::user::UserId;

/// Unique identifier for a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(transparent)]
pub struct DeviceId(pub Uuid);

impl DeviceId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for DeviceId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for DeviceId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Lifecycle status of a registered device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceStatus {
    /// Credential registered but attestation not yet verified.
    Pending,
    /// Device is fully registered and may be used for authentication.
    Active,
    /// Device has been revoked and may not be used for authentication.
    Revoked,
}

impl DeviceStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Active => "active",
            Self::Revoked => "revoked",
        }
    }

    pub fn is_usable(self) -> bool {
        self == Self::Active
    }
}

impl std::fmt::Display for DeviceStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// A registered authenticator device.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Device {
    pub id: DeviceId,
    pub user_id: UserId,
    /// Human-readable label (e.g. "iPhone 15", "YubiKey 5").
    pub name: String,
    pub status: DeviceStatus,
    /// Authenticator Attestation GUID — identifies the authenticator model.
    pub aaguid: Option<String>,
    /// WebAuthn attestation format: "none", "packed", "tpm", etc.
    pub attestation_fmt: String,
    /// Timestamp of most recent successful assertion with this device.
    pub last_used_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Device {
    /// Create a new device in the `Pending` state.
    ///
    /// The device moves to `Active` once the registration ceremony is
    /// verified successfully.
    pub fn new(user_id: UserId, name: String) -> Self {
        let now = Utc::now();
        Self {
            id: DeviceId::new(),
            user_id,
            name,
            status: DeviceStatus::Pending,
            aaguid: None,
            attestation_fmt: "none".to_string(),
            last_used_at: None,
            created_at: now,
            updated_at: now,
        }
    }

    /// Activate the device after successful attestation verification.
    pub fn activate(&mut self, aaguid: Option<String>, attestation_fmt: String) {
        self.status = DeviceStatus::Active;
        self.aaguid = aaguid;
        self.attestation_fmt = attestation_fmt;
        self.updated_at = Utc::now();
    }

    /// Revoke the device, preventing further use.
    pub fn revoke(&mut self) {
        self.status = DeviceStatus::Revoked;
        self.updated_at = Utc::now();
    }

    /// Record that this device was used for a successful assertion.
    pub fn record_use(&mut self) {
        let now = Utc::now();
        self.last_used_at = Some(now);
        self.updated_at = now;
    }

    pub fn is_usable(&self) -> bool {
        self.status.is_usable()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mock_user_id() -> UserId {
        UserId(Uuid::new_v4())
    }

    #[test]
    fn new_device_is_pending() {
        let device = Device::new(mock_user_id(), "YubiKey 5".to_string());
        assert_eq!(device.status, DeviceStatus::Pending);
        assert!(!device.is_usable());
    }

    #[test]
    fn activate_device() {
        let mut device = Device::new(mock_user_id(), "iPhone 15".to_string());
        device.activate(
            Some("00000000-0000-0000-0000-000000000000".to_string()),
            "packed".to_string(),
        );
        assert_eq!(device.status, DeviceStatus::Active);
        assert!(device.is_usable());
        assert_eq!(device.attestation_fmt, "packed");
    }

    #[test]
    fn revoke_device() {
        let mut device = Device::new(mock_user_id(), "Old Phone".to_string());
        device.activate(None, "none".to_string());
        device.revoke();
        assert_eq!(device.status, DeviceStatus::Revoked);
        assert!(!device.is_usable());
    }

    #[test]
    fn record_use_updates_last_used_at() {
        let mut device = Device::new(mock_user_id(), "Hardware Key".to_string());
        device.activate(None, "none".to_string());
        assert!(device.last_used_at.is_none());
        device.record_use();
        assert!(device.last_used_at.is_some());
    }
}
