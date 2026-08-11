// Copyright (c) 2026 HavenPay Technologies Limited

//! Domain Event abstractions and strongly-typed system event schemas.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Metadata attached to every event for lineage, tracing, and versioning.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EventMetadata {
    pub event_id: Uuid,
    pub correlation_id: Uuid,
    pub causation_id: Option<Uuid>,
    pub timestamp: DateTime<Utc>,
    pub producer: String,
    pub schema_version: u32,
}

impl EventMetadata {
    pub fn new(producer: impl Into<String>, schema_version: u32) -> Self {
        Self {
            event_id: Uuid::new_v4(),
            correlation_id: Uuid::new_v4(),
            causation_id: None,
            timestamp: Utc::now(),
            producer: producer.into(),
            schema_version,
        }
    }

    pub fn with_correlation(mut self, correlation_id: Uuid, causation_id: Option<Uuid>) -> Self {
        self.correlation_id = correlation_id;
        self.causation_id = causation_id;
        self
    }
}

/// An envelope wrapping a typed domain event with standard metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventEnvelope {
    pub metadata: EventMetadata,
    pub event: DomainEvent,
}

impl EventEnvelope {
    pub fn new(producer: impl Into<String>, schema_version: u32, event: DomainEvent) -> Self {
        Self {
            metadata: EventMetadata::new(producer, schema_version),
            event,
        }
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_event_metadata_creation_and_builder() {
        let meta = EventMetadata::new("identity-service", 1);
        assert_eq!(meta.producer, "identity-service");
        assert_eq!(meta.schema_version, 1);
        assert!(meta.causation_id.is_none());

        let corr_id = Uuid::new_v4();
        let cause_id = Uuid::new_v4();
        let updated = meta.with_correlation(corr_id, Some(cause_id));

        assert_eq!(updated.correlation_id, corr_id);
        assert_eq!(updated.causation_id, Some(cause_id));
    }

    #[test]
    fn test_event_envelope_creation() {
        let event = DomainEvent::UserActivated {
            user_id: Uuid::new_v4(),
            occurred_at: Utc::now(),
        };
        let envelope = EventEnvelope::new("identity-service", 2, event.clone());
        assert_eq!(envelope.metadata.producer, "identity-service");
        assert_eq!(envelope.metadata.schema_version, 2);
        assert_eq!(envelope.event.event_type(), "user_activated");
    }

    #[test]
    fn test_domain_event_types_and_serde() {
        let now = Utc::now();
        let uid = Uuid::new_v4();
        let iid = Uuid::new_v4();
        let pid = Uuid::new_v4();

        let events = vec![
            (
                DomainEvent::UserRegistered {
                    user_id: uid,
                    display_name: Some("Alice".into()),
                    occurred_at: now,
                },
                "user_registered",
            ),
            (
                DomainEvent::UserActivated {
                    user_id: uid,
                    occurred_at: now,
                },
                "user_activated",
            ),
            (
                DomainEvent::JournalEntryPosted {
                    entry_id: Uuid::new_v4(),
                    idempotency_key: Uuid::new_v4(),
                    description: "Deposit".into(),
                    occurred_at: now,
                },
                "journal_entry_posted",
            ),
            (
                DomainEvent::PaymentInvoiceCreated {
                    invoice_id: iid,
                    user_id: uid,
                    amount_sats: 1000,
                    occurred_at: now,
                },
                "payment_invoice_created",
            ),
            (
                DomainEvent::PaymentSettled {
                    payment_id: pid,
                    invoice_id: iid,
                    user_id: uid,
                    amount_sats: 1000,
                    fee_sats: 10,
                    occurred_at: now,
                },
                "payment_settled",
            ),
            (
                DomainEvent::PolicyCreated {
                    policy_id: Uuid::new_v4(),
                    policy_name: "Default Policy".into(),
                    created_by: uid,
                    occurred_at: now,
                },
                "policy_created",
            ),
        ];

        for (event, expected_type) in events {
            assert_eq!(event.event_type(), expected_type);

            let json = serde_json::to_string(&event).expect("serde serialize");
            let deserialized: DomainEvent = serde_json::from_str(&json).expect("serde deserialize");
            assert_eq!(deserialized.event_type(), expected_type);
        }
    }
}
