//! Domain Event abstractions and strongly-typed system event schemas.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// System-wide domain events emitted across domain boundaries.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event_type", content = "payload", rename_all = "snake_case")]
pub enum DomainEvent {
    UserRegistered {
        user_id: Uuid,
        display_name: Option<String>,
        occurred_at: DateTime<Utc>,
    },
    UserActivated {
        user_id: Uuid,
        occurred_at: DateTime<Utc>,
    },
    JournalEntryPosted {
        entry_id: Uuid,
        idempotency_key: Uuid,
        description: String,
        occurred_at: DateTime<Utc>,
    },
    PaymentInvoiceCreated {
        invoice_id: Uuid,
        user_id: Uuid,
        amount_sats: u64,
        occurred_at: DateTime<Utc>,
    },
    PaymentSettled {
        payment_id: Uuid,
        invoice_id: Uuid,
        user_id: Uuid,
        amount_sats: u64,
        fee_sats: u64,
        occurred_at: DateTime<Utc>,
    },
    PolicyCreated {
        policy_id: Uuid,
        policy_name: String,
        created_by: Uuid,
        occurred_at: DateTime<Utc>,
    },
}

impl DomainEvent {
    pub fn event_type(&self) -> &'static str {
        match self {
            Self::UserRegistered { .. } => "user_registered",
            Self::UserActivated { .. } => "user_activated",
            Self::JournalEntryPosted { .. } => "journal_entry_posted",
            Self::PaymentInvoiceCreated { .. } => "payment_invoice_created",
            Self::PaymentSettled { .. } => "payment_settled",
            Self::PolicyCreated { .. } => "policy_created",
        }
    }
}
