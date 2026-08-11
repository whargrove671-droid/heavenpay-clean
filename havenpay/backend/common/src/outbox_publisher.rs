// Copyright (c) 2026 HavenPay Technologies Limited

//! Background Outbox Publisher.
//!
//! Polls the `outbox_events` table for pending rows, publishes each to
//! the [`EventBus`](super::event_bus::EventBus), and marks them as
//! published.  If publishing fails, the row's retry count is incremented;
//! once `max_retries` is exhausted the row transitions to `dead_letter`.
//!
//! # Usage
//!
//! ```ignore
//! let publisher = OutboxPublisher::new(outbox_repo, event_bus);
//! let handle = publisher.start(Duration::from_millis(500), shutdown_rx);
//! ```

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;
use tracing;

use crate::event_bus::EventBus;
use crate::events::DomainEvent;
use crate::outbox::OutboxRepository;

/// Compute exponential backoff duration based on attempt number.
pub fn compute_exponential_backoff(attempt: u32, base: Duration, max_delay: Duration) -> Duration {
    let multiplier = 2u64.saturating_pow(attempt.min(10));
    let millis = base.as_millis().saturating_mul(multiplier as u128);
    Duration::from_millis(millis as u64).min(max_delay)
}

/// Configuration for the background outbox publisher loop.
pub struct OutboxPublisher {
    outbox_repo: Arc<dyn OutboxRepository>,
    event_bus: Arc<dyn EventBus>,
    batch_size: i64,
    base_interval: Duration,
    max_interval: Duration,
}

impl OutboxPublisher {
    pub fn new(outbox_repo: Arc<dyn OutboxRepository>, event_bus: Arc<dyn EventBus>) -> Self {
        Self {
            outbox_repo,
            event_bus,
            batch_size: 100,
            base_interval: Duration::from_millis(200),
            max_interval: Duration::from_secs(10),
        }
    }

    pub fn with_batch_size(mut self, batch_size: i64) -> Self {
        self.batch_size = batch_size;
        self
    }

    pub fn with_backoff_limits(mut self, base: Duration, max: Duration) -> Self {
        self.base_interval = base;
        self.max_interval = max;
        self
    }

    /// Start the publisher loop as a background Tokio task.
    ///
    /// The loop polls with exponential backoff on consecutive empty or error cycles
    /// and stops when `shutdown` fires.
    pub fn start(
        self,
        interval: Duration,
        mut shutdown: watch::Receiver<bool>,
    ) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            tracing::info!(
                batch_size = self.batch_size,
                interval_ms = interval.as_millis() as u64,
                "outbox publisher started"
            );

            let mut consecutive_failures = 0u32;

            loop {
                let current_delay = if consecutive_failures == 0 {
                    interval
                } else {
                    compute_exponential_backoff(
                        consecutive_failures,
                        self.base_interval,
                        self.max_interval,
                    )
                };

                tokio::select! {
                    _ = shutdown.changed() => {
                        tracing::info!("outbox publisher received shutdown signal");
                        break;
                    }
                    _ = tokio::time::sleep(current_delay) => {
                        match self.publish_batch().await {
                            Ok(count) => {
                                if count > 0 {
                                    consecutive_failures = 0;
                                }
                            }
                            Err(err) => {
                                consecutive_failures += 1;
                                tracing::error!(
                                    error = %err,
                                    consecutive_failures,
                                    next_backoff_ms = current_delay.as_millis() as u64,
                                    "outbox publisher batch execution encountered an error"
                                );
                            }
                        }
                    }
                }
            }

            tracing::info!("outbox publisher stopped");
        })
    }

    /// Fetch and publish one batch of pending outbox events.
    pub async fn publish_batch(&self) -> Result<usize, Box<dyn std::error::Error + Send + Sync>> {
        let events = self.outbox_repo.fetch_pending(self.batch_size).await?;

        if events.is_empty() {
            return Ok(0);
        }

        let count = events.len();
        tracing::debug!(count, "publishing outbox batch");

        for event in events {
            match self.try_publish_event(&event).await {
                Ok(()) => {
                    self.outbox_repo.mark_published(event.id).await?;
                    tracing::debug!(
                        event_id = %event.id,
                        event_type = %event.event_type,
                        version = event.version,
                        producer = %event.producer,
                        "outbox event published successfully"
                    );
                }
                Err(err) => {
                    let next_retry = event.retry_count + 1;
                    let is_dlq = next_retry >= event.max_retries;
                    tracing::warn!(
                        event_id = %event.id,
                        event_type = %event.event_type,
                        retry_count = event.retry_count,
                        max_retries = event.max_retries,
                        is_dead_letter = is_dlq,
                        error = %err,
                        "outbox event publication failed"
                    );
                    self.outbox_repo
                        .mark_retry_or_fail(event.id, event.max_retries)
                        .await?;
                }
            }
        }

        Ok(count)
    }

    /// Attempt to deserialise the outbox payload into a `DomainEvent` and
    /// publish it to the event bus.
    async fn try_publish_event(
        &self,
        event: &crate::outbox::OutboxEvent,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let domain_event: DomainEvent = serde_json::from_value(event.payload.clone())?;
        self.event_bus.publish(domain_event).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event_bus::InMemoryEventBus;
    use crate::outbox::{OutboxEvent, OutboxStatus};
    use std::sync::Mutex;
    use uuid::Uuid;

    /// A mock outbox repository that returns pre-loaded events.
    struct MockOutboxRepo {
        events: Mutex<Vec<OutboxEvent>>,
        published_ids: Mutex<Vec<Uuid>>,
        failed_ids: Mutex<Vec<Uuid>>,
    }

    impl MockOutboxRepo {
        fn new(events: Vec<OutboxEvent>) -> Self {
            Self {
                events: Mutex::new(events),
                published_ids: Mutex::new(vec![]),
                failed_ids: Mutex::new(vec![]),
            }
        }
    }

    #[async_trait::async_trait]
    impl OutboxRepository for MockOutboxRepo {
        async fn insert_event(
            &self,
            _tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
            _event: &OutboxEvent,
        ) -> Result<(), crate::repository::CommonRepositoryError> {
            Ok(())
        }

        async fn fetch_pending(
            &self,
            _batch_size: i64,
        ) -> Result<Vec<OutboxEvent>, crate::repository::CommonRepositoryError> {
            let mut events = self.events.lock().unwrap();
            let batch = events.drain(..).collect();
            Ok(batch)
        }

        async fn mark_published(
            &self,
            event_id: Uuid,
        ) -> Result<(), crate::repository::CommonRepositoryError> {
            self.published_ids.lock().unwrap().push(event_id);
            Ok(())
        }

        async fn mark_retry_or_fail(
            &self,
            event_id: Uuid,
            _max_retries: i32,
        ) -> Result<(), crate::repository::CommonRepositoryError> {
            self.failed_ids.lock().unwrap().push(event_id);
            Ok(())
        }
    }

    #[tokio::test]
    async fn publisher_publishes_valid_event() {
        let event_id = Uuid::new_v4();
        let payload = serde_json::to_value(DomainEvent::UserRegistered {
            user_id: Uuid::new_v4(),
            display_name: Some("Alice".to_string()),
            occurred_at: chrono::Utc::now(),
        })
        .unwrap();

        let outbox_event = OutboxEvent {
            id: event_id,
            aggregate_id: Uuid::new_v4(),
            event_type: "user_registered".to_string(),
            payload,
            status: OutboxStatus::Pending,
            retry_count: 0,
            max_retries: 5,
            version: 1,
            correlation_id: Some(Uuid::new_v4()),
            causation_id: None,
            producer: "test".to_string(),
            created_at: chrono::Utc::now(),
            published_at: None,
        };

        let repo = Arc::new(MockOutboxRepo::new(vec![outbox_event]));
        let bus: Arc<dyn EventBus> = Arc::new(InMemoryEventBus::new(16));

        let publisher = OutboxPublisher::new(repo.clone(), bus);
        let count = publisher.publish_batch().await.unwrap();

        assert_eq!(count, 1);
        assert_eq!(repo.published_ids.lock().unwrap().len(), 1);
        assert_eq!(repo.published_ids.lock().unwrap()[0], event_id);
    }

    #[tokio::test]
    async fn publisher_retries_invalid_payload() {
        let event_id = Uuid::new_v4();
        let outbox_event = OutboxEvent {
            id: event_id,
            aggregate_id: Uuid::new_v4(),
            event_type: "unknown".to_string(),
            payload: serde_json::json!({"garbage": true}),
            status: OutboxStatus::Pending,
            retry_count: 0,
            max_retries: 5,
            version: 1,
            correlation_id: Some(Uuid::new_v4()),
            causation_id: None,
            producer: "test".to_string(),
            created_at: chrono::Utc::now(),
            published_at: None,
        };

        let repo = Arc::new(MockOutboxRepo::new(vec![outbox_event]));
        let bus: Arc<dyn EventBus> = Arc::new(InMemoryEventBus::new(16));

        let publisher = OutboxPublisher::new(repo.clone(), bus);
        let count = publisher.publish_batch().await.unwrap();

        assert_eq!(count, 1);
        assert!(repo.published_ids.lock().unwrap().is_empty());
        assert_eq!(repo.failed_ids.lock().unwrap().len(), 1);
        assert_eq!(repo.failed_ids.lock().unwrap()[0], event_id);
    }

    #[test]
    fn exponential_backoff_calculation() {
        let base = Duration::from_millis(100);
        let max = Duration::from_secs(5);

        assert_eq!(
            compute_exponential_backoff(0, base, max),
            Duration::from_millis(100)
        );
        assert_eq!(
            compute_exponential_backoff(1, base, max),
            Duration::from_millis(200)
        );
        assert_eq!(
            compute_exponential_backoff(2, base, max),
            Duration::from_millis(400)
        );
        assert_eq!(
            compute_exponential_backoff(10, base, max),
            Duration::from_millis(5000)
        );
    }
}
