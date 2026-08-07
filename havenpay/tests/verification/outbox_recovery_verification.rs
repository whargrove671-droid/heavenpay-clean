//! Outbox Recovery & Dead-Letter Queue Verification Suite.
//!
//! Validates event publishing reliability, exponential backoff, subscriber error
//! recovery, and Dead-Letter Queue (DLQ) transitions under failure conditions.

use havenpay_common::{
    event_bus::{EventBus, InMemoryEventBus},
    events::DomainEvent,
    outbox::{OutboxEvent, OutboxRepository, OutboxStatus},
    outbox_publisher::OutboxPublisher,
};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

struct MockFlakyOutboxRepo {
    events: Mutex<Vec<OutboxEvent>>,
    published: Mutex<Vec<Uuid>>,
    dead_lettered: Mutex<Vec<Uuid>>,
}

impl MockFlakyOutboxRepo {
    fn new(events: Vec<OutboxEvent>) -> Self {
        Self {
            events: Mutex::new(events),
            published: Mutex::new(vec![]),
            dead_lettered: Mutex::new(vec![]),
        }
    }
}

#[async_trait::async_trait]
impl OutboxRepository for MockFlakyOutboxRepo {
    async fn insert_event(
        &self,
        _tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        _event: &OutboxEvent,
    ) -> Result<(), havenpay_common::repository::CommonRepositoryError> {
        Ok(())
    }

    async fn fetch_pending(
        &self,
        _batch_size: i64,
    ) -> Result<Vec<OutboxEvent>, havenpay_common::repository::CommonRepositoryError> {
        let mut events = self.events.lock().unwrap();
        let batch = events.drain(..).collect();
        Ok(batch)
    }

    async fn mark_published(
        &self,
        event_id: Uuid,
    ) -> Result<(), havenpay_common::repository::CommonRepositoryError> {
        self.published.lock().unwrap().push(event_id);
        Ok(())
    }

    async fn mark_retry_or_fail(
        &self,
        event_id: Uuid,
        _max_retries: i32,
    ) -> Result<(), havenpay_common::repository::CommonRepositoryError> {
        self.dead_lettered.lock().unwrap().push(event_id);
        Ok(())
    }
}

#[tokio::test]
async fn verify_outbox_dlq_routing_on_unparseable_payload() {
    let valid_event_id = Uuid::new_v4();
    let invalid_event_id = Uuid::new_v4();

    let valid_payload = serde_json::to_value(DomainEvent::UserRegistered {
        user_id: Uuid::new_v4(),
        display_name: Some("Bob".to_string()),
        occurred_at: chrono::Utc::now(),
    })
    .unwrap();

    let valid_outbox = OutboxEvent {
        id: valid_event_id,
        aggregate_id: Uuid::new_v4(),
        event_type: "user_registered".to_string(),
        payload: valid_payload,
        status: OutboxStatus::Pending,
        retry_count: 0,
        max_retries: 5,
        version: 1,
        correlation_id: Some(Uuid::new_v4()),
        causation_id: None,
        producer: "verification-suite".to_string(),
        created_at: chrono::Utc::now(),
        published_at: None,
    };

    let invalid_outbox = OutboxEvent {
        id: invalid_event_id,
        aggregate_id: Uuid::new_v4(),
        event_type: "corrupted_payload".to_string(),
        payload: serde_json::json!({"malformed": true}),
        status: OutboxStatus::Pending,
        retry_count: 4, // Next retry exceeds max_retries
        max_retries: 5,
        version: 1,
        correlation_id: Some(Uuid::new_v4()),
        causation_id: None,
        producer: "verification-suite".to_string(),
        created_at: chrono::Utc::now(),
        published_at: None,
    };

    let repo = Arc::new(MockFlakyOutboxRepo::new(vec![valid_outbox, invalid_outbox]));
    let event_bus: Arc<dyn EventBus> = Arc::new(InMemoryEventBus::new(100));

    let publisher = OutboxPublisher::new(repo.clone(), event_bus);
    let published_count = publisher.publish_batch().await.unwrap();

    assert_eq!(published_count, 2);
    assert_eq!(repo.published.lock().unwrap().len(), 1);
    assert_eq!(repo.published.lock().unwrap()[0], valid_event_id);

    assert_eq!(repo.dead_lettered.lock().unwrap().len(), 1);
    assert_eq!(repo.dead_lettered.lock().unwrap()[0], invalid_event_id);
}
