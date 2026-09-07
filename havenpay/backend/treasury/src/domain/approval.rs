// Copyright (c) 2026 HavenPay Technologies Limited

//! Multi-signature admin approval workflow domain model & state machine.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ApprovalRequestId(pub Uuid);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalStatus {
    Pending,
    Approved,
    Rejected,
    Expired,
}

impl ApprovalStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::Expired => "expired",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalSignature {
    pub id: Uuid,
    pub request_id: ApprovalRequestId,
    pub admin_id: Uuid,
    pub signed_at: chrono::DateTime<chrono::Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature_hex: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_key_hex: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalRequest {
    pub id: ApprovalRequestId,
    pub requester_id: Uuid,
    pub action_type: String,
    pub payload_json: serde_json::Value,
    pub required_approvals: u32,
    pub current_approvals: u32,
    pub status: ApprovalStatus,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

impl ApprovalRequest {
    pub fn new(
        requester_id: Uuid,
        action_type: String,
        payload_json: serde_json::Value,
        required_approvals: u32,
        ttl_hours: i64,
    ) -> Self {
        let now = chrono::Utc::now();
        Self {
            id: ApprovalRequestId(Uuid::new_v4()),
            requester_id,
            action_type,
            payload_json,
            required_approvals,
            current_approvals: 0,
            status: ApprovalStatus::Pending,
            created_at: now,
            expires_at: now + chrono::Duration::hours(ttl_hours),
        }
    }

    /// Compute the deterministic canonical SHA-256 digest of this approval request.
    /// Message format: `havenpay:treasury:v1:{request_id}:{action_type}:{payload_sha256}:{expires_at_timestamp}`
    pub fn canonical_digest(&self) -> [u8; 32] {
        use sha2::{Digest, Sha256};
        let payload_bytes = serde_json::to_vec(&self.payload_json).unwrap_or_default();
        let payload_hash = hex::encode(Sha256::digest(&payload_bytes));
        let canonical_str = format!(
            "havenpay:treasury:v1:{}:{}:{}:{}",
            self.id.0,
            self.action_type,
            payload_hash,
            self.expires_at.timestamp()
        );
        let mut hasher = Sha256::new();
        hasher.update(canonical_str.as_bytes());
        hasher.finalize().into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_approval_status_as_str() {
        assert_eq!(ApprovalStatus::Pending.as_str(), "pending");
        assert_eq!(ApprovalStatus::Approved.as_str(), "approved");
        assert_eq!(ApprovalStatus::Rejected.as_str(), "rejected");
        assert_eq!(ApprovalStatus::Expired.as_str(), "expired");
    }

    #[test]
    fn test_approval_request_creation() {
        let req_id = Uuid::new_v4();
        let payload = serde_json::json!({"amount": 1000000});
        let req = ApprovalRequest::new(req_id, "TRANSFER".to_string(), payload.clone(), 3, 24);

        assert_eq!(req.requester_id, req_id);
        assert_eq!(req.action_type, "TRANSFER");
        assert_eq!(req.payload_json, payload);
        assert_eq!(req.required_approvals, 3);
        assert_eq!(req.current_approvals, 0);
        assert_eq!(req.status, ApprovalStatus::Pending);
    }
}
