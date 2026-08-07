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
