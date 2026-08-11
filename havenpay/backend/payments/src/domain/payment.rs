// Copyright (c) 2026 HavenPay Technologies Limited

//! Outbound Lightning payment domain model & state machine.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PaymentId(pub Uuid);

/// Status of an outbound Lightning payment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentStatus {
    Pending,
    Succeeded,
    Failed,
}

impl PaymentStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
        }
    }
}

/// Outbound Lightning payment record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Payment {
    pub id: PaymentId,
    pub user_id: uuid::Uuid,
    pub payment_hash: String,
    pub preimage: Option<String>,
    pub amount_msat: u64,
    pub fee_msat: u64,
    pub status: PaymentStatus,
    pub failure_reason: Option<String>,
    pub idempotency_key: Uuid,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl Payment {
    pub fn new(
        user_id: uuid::Uuid,
        payment_hash: String,
        amount_msat: u64,
        idempotency_key: Uuid,
    ) -> Self {
        Self {
            id: PaymentId(Uuid::new_v4()),
            user_id,
            payment_hash,
            preimage: None,
            amount_msat,
            fee_msat: 0,
            status: PaymentStatus::Pending,
            failure_reason: None,
            idempotency_key,
            created_at: chrono::Utc::now(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_payment_status_as_str() {
        assert_eq!(PaymentStatus::Pending.as_str(), "pending");
        assert_eq!(PaymentStatus::Succeeded.as_str(), "succeeded");
        assert_eq!(PaymentStatus::Failed.as_str(), "failed");
    }

    #[test]
    fn test_payment_creation() {
        let user_id = Uuid::new_v4();
        let key = Uuid::new_v4();
        let pay = Payment::new(user_id, "hash456".to_string(), 500_000, key);

        assert_eq!(pay.user_id, user_id);
        assert_eq!(pay.payment_hash, "hash456");
        assert_eq!(pay.amount_msat, 500_000);
        assert_eq!(pay.status, PaymentStatus::Pending);
        assert_eq!(pay.idempotency_key, key);
        assert!(pay.preimage.is_none());
    }
}
