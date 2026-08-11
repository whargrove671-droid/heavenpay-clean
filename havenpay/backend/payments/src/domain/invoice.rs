// Copyright (c) 2026 HavenPay Technologies Limited

//! Lightning invoice domain model & state machine.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct InvoiceId(pub Uuid);

/// Lifecycle status of an inbound Lightning invoice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvoiceStatus {
    Pending,
    Settled,
    Expired,
    Cancelled,
}

impl InvoiceStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Settled => "settled",
            Self::Expired => "expired",
            Self::Cancelled => "cancelled",
        }
    }
}

/// Inbound Lightning invoice entity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Invoice {
    pub id: InvoiceId,
    pub user_id: uuid::Uuid,
    pub payment_hash: String,
    pub bolt11: String,
    pub amount_msat: u64,
    pub status: InvoiceStatus,
    pub description: String,
    pub expires_at: chrono::DateTime<chrono::Utc>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub settled_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl Invoice {
    pub fn new(
        user_id: uuid::Uuid,
        payment_hash: String,
        bolt11: String,
        amount_msat: u64,
        description: String,
        expires_at: chrono::DateTime<chrono::Utc>,
    ) -> Self {
        Self {
            id: InvoiceId(Uuid::new_v4()),
            user_id,
            payment_hash,
            bolt11,
            amount_msat,
            status: InvoiceStatus::Pending,
            description,
            expires_at,
            created_at: chrono::Utc::now(),
            settled_at: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn test_invoice_status_as_str() {
        assert_eq!(InvoiceStatus::Pending.as_str(), "pending");
        assert_eq!(InvoiceStatus::Settled.as_str(), "settled");
        assert_eq!(InvoiceStatus::Expired.as_str(), "expired");
        assert_eq!(InvoiceStatus::Cancelled.as_str(), "cancelled");
    }

    #[test]
    fn test_invoice_creation() {
        let user_id = Uuid::new_v4();
        let expires_at = Utc::now() + chrono::Duration::hours(1);
        let inv = Invoice::new(
            user_id,
            "hash123".to_string(),
            "lnbc100n...".to_string(),
            100_000,
            "Test invoice".to_string(),
            expires_at,
        );

        assert_eq!(inv.user_id, user_id);
        assert_eq!(inv.payment_hash, "hash123");
        assert_eq!(inv.bolt11, "lnbc100n...");
        assert_eq!(inv.amount_msat, 100_000);
        assert_eq!(inv.status, InvoiceStatus::Pending);
        assert!(inv.settled_at.is_none());
    }
}
