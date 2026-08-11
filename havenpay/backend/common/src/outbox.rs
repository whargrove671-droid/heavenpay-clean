// Copyright (c) 2026 HavenPay Technologies Limited

//! Transactional Outbox Pattern.
//!
//! Provides the `OutboxEvent` struct and `OutboxRepository` trait for writing
//! domain events atomically within database transactions.  A background
//! publisher ([`super::outbox_publisher`]) polls pending rows and reliably
//! publishes them to the [`EventBus`](super::event_bus::EventBus).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use async_trait::async_trait;
use sqlx::Row;

// ── Data model ───────────────────────────────────────────────────────────

/// Processing status of an outbox event row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutboxStatus {
    Pending,
    Published,
    Failed,
    DeadLetter,
}

impl OutboxStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Published => "published",
            Self::Failed => "failed",
            Self::DeadLetter => "dead_letter",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Self {
        match s {
            "published" => Self::Published,
            "failed" => Self::Failed,
            "dead_letter" => Self::DeadLetter,
            _ => Self::Pending,
        }
    }
}

/// A single outbox event row written atomically with the business transaction.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutboxEvent {
    pub id: Uuid,
    pub aggregate_id: Uuid,
    pub event_type: String,
    pub payload: serde_json::Value,
    pub status: OutboxStatus,
    pub retry_count: i32,
    pub max_retries: i32,
    pub version: u32,
    pub correlation_id: Option<Uuid>,
    pub causation_id: Option<Uuid>,
    pub producer: String,
    pub created_at: DateTime<Utc>,
    pub published_at: Option<DateTime<Utc>>,
}

impl OutboxEvent {
    /// Create a new pending outbox event with default metadata.
    pub fn new(aggregate_id: Uuid, event_type: &str, payload: serde_json::Value) -> Self {
        Self {
            id: Uuid::new_v4(),
            aggregate_id,
            event_type: event_type.to_string(),
            payload,
            status: OutboxStatus::Pending,
            retry_count: 0,
            max_retries: 5,
            version: 1,
            correlation_id: Some(Uuid::new_v4()),
            causation_id: None,
            producer: "havenpay-backend".to_string(),
            created_at: Utc::now(),
            published_at: None,
        }
    }

    /// Builder option for metadata correlation tracking.
    pub fn with_metadata(
        mut self,
        version: u32,
        correlation_id: Uuid,
        causation_id: Option<Uuid>,
        producer: impl Into<String>,
    ) -> Self {
        self.version = version;
        self.correlation_id = Some(correlation_id);
        self.causation_id = causation_id;
        self.producer = producer.into();
        self
    }
}

// ── Repository trait ─────────────────────────────────────────────────────

/// Outbox persistence abstraction.
///
/// Implementations should use the *same* SQL transaction as the business
/// write to guarantee atomicity (no event is lost after a committed ledger
/// entry).
#[async_trait]
pub trait OutboxRepository: Send + Sync {
    /// Insert an outbox event inside an existing transaction.
    async fn insert_event(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        event: &OutboxEvent,
    ) -> Result<(), crate::repository::CommonRepositoryError>;

    /// Fetch the next batch of pending events ordered by creation time.
    async fn fetch_pending(
        &self,
        batch_size: i64,
    ) -> Result<Vec<OutboxEvent>, crate::repository::CommonRepositoryError>;

    /// Mark an event as successfully published.
    async fn mark_published(
        &self,
        event_id: Uuid,
    ) -> Result<(), crate::repository::CommonRepositoryError>;

    /// Increment retry count and optionally mark as failed/dead_letter when max retries
    /// have been exhausted.
    async fn mark_retry_or_fail(
        &self,
        event_id: Uuid,
        max_retries: i32,
    ) -> Result<(), crate::repository::CommonRepositoryError>;
}

// ── PostgreSQL implementation ────────────────────────────────────────────

/// PostgreSQL-backed outbox repository.
#[derive(Clone)]
pub struct PgOutboxRepository {
    pool: sqlx::PgPool,
}

impl PgOutboxRepository {
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl OutboxRepository for PgOutboxRepository {
    async fn insert_event(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        event: &OutboxEvent,
    ) -> Result<(), crate::repository::CommonRepositoryError> {
        sqlx::query(
            r#"
            INSERT INTO outbox_events (id, aggregate_id, event_type, payload, status, retry_count, max_retries, created_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            "#,
        )
        .bind(event.id)
        .bind(event.aggregate_id)
        .bind(&event.event_type)
        .bind(&event.payload)
        .bind(event.status.as_str())
        .bind(event.retry_count)
        .bind(event.max_retries)
        .bind(event.created_at)
        .execute(&mut **tx)
        .await?;

        Ok(())
    }

    async fn fetch_pending(
        &self,
        batch_size: i64,
    ) -> Result<Vec<OutboxEvent>, crate::repository::CommonRepositoryError> {
        let rows = sqlx::query(
            r#"
            SELECT id, aggregate_id, event_type, payload, status, retry_count, max_retries, created_at, published_at
            FROM outbox_events
            WHERE status = 'pending'
            ORDER BY created_at ASC
            LIMIT $1
            FOR UPDATE SKIP LOCKED
            "#,
        )
        .bind(batch_size)
        .fetch_all(&self.pool)
        .await?;

        let events = rows
            .into_iter()
            .map(|r| OutboxEvent {
                id: r.get("id"),
                aggregate_id: r.get("aggregate_id"),
                event_type: r.get("event_type"),
                payload: r.get("payload"),
                status: OutboxStatus::from_str(r.get::<String, _>("status").as_str()),
                retry_count: r.get("retry_count"),
                max_retries: r.get("max_retries"),
                version: 1,
                correlation_id: Some(Uuid::new_v4()),
                causation_id: None,
                producer: "havenpay-backend".to_string(),
                created_at: r.get("created_at"),
                published_at: r.get("published_at"),
            })
            .collect();

        Ok(events)
    }

    async fn mark_published(
        &self,
        event_id: Uuid,
    ) -> Result<(), crate::repository::CommonRepositoryError> {
        sqlx::query(
            r#"
            UPDATE outbox_events
            SET status = 'published', published_at = now()
            WHERE id = $1
            "#,
        )
        .bind(event_id)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn mark_retry_or_fail(
        &self,
        event_id: Uuid,
        max_retries: i32,
    ) -> Result<(), crate::repository::CommonRepositoryError> {
        sqlx::query(
            r#"
            UPDATE outbox_events
            SET retry_count = retry_count + 1,
                status = CASE WHEN retry_count + 1 >= $2 THEN 'dead_letter' ELSE 'pending' END
            WHERE id = $1
            "#,
        )
        .bind(event_id)
        .bind(max_retries)
        .execute(&self.pool)
        .await?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    pub struct InMemoryOutboxRepository {
        pub events: Arc<Mutex<Vec<OutboxEvent>>>,
    }

    #[async_trait]
    impl OutboxRepository for InMemoryOutboxRepository {
        async fn insert_event(
            &self,
            _tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
            event: &OutboxEvent,
        ) -> Result<(), crate::repository::CommonRepositoryError> {
            self.events.lock().unwrap().push(event.clone());
            Ok(())
        }

        async fn fetch_pending(
            &self,
            batch_size: i64,
        ) -> Result<Vec<OutboxEvent>, crate::repository::CommonRepositoryError> {
            let events = self.events.lock().unwrap();
            let pending: Vec<OutboxEvent> = events
                .iter()
                .filter(|e| e.status == OutboxStatus::Pending)
                .take(batch_size as usize)
                .cloned()
                .collect();
            Ok(pending)
        }

        async fn mark_published(
            &self,
            event_id: Uuid,
        ) -> Result<(), crate::repository::CommonRepositoryError> {
            let mut events = self.events.lock().unwrap();
            if let Some(event) = events.iter_mut().find(|e| e.id == event_id) {
                event.status = OutboxStatus::Published;
                event.published_at = Some(Utc::now());
            }
            Ok(())
        }

        async fn mark_retry_or_fail(
            &self,
            event_id: Uuid,
            max_retries: i32,
        ) -> Result<(), crate::repository::CommonRepositoryError> {
            let mut events = self.events.lock().unwrap();
            if let Some(event) = events.iter_mut().find(|e| e.id == event_id) {
                event.retry_count += 1;
                if event.retry_count >= max_retries {
                    event.status = OutboxStatus::DeadLetter;
                } else {
                    event.status = OutboxStatus::Pending;
                }
            }
            Ok(())
        }
    }

    #[test]
    fn outbox_event_new_is_pending() {
        let event = OutboxEvent::new(
            Uuid::new_v4(),
            "journal_entry_posted",
            serde_json::json!({"entry_id": "abc"}),
        );
        assert_eq!(event.status, OutboxStatus::Pending);
        assert_eq!(event.retry_count, 0);
        assert_eq!(event.version, 1);
        assert!(event.published_at.is_none());
    }

    #[test]
    fn outbox_status_roundtrip() {
        assert_eq!(OutboxStatus::Pending.as_str(), "pending");
        assert_eq!(OutboxStatus::Published.as_str(), "published");
        assert_eq!(OutboxStatus::Failed.as_str(), "failed");
        assert_eq!(OutboxStatus::DeadLetter.as_str(), "dead_letter");

        assert_eq!(OutboxStatus::from_str("pending"), OutboxStatus::Pending);
        assert_eq!(OutboxStatus::from_str("published"), OutboxStatus::Published);
        assert_eq!(OutboxStatus::from_str("failed"), OutboxStatus::Failed);
        assert_eq!(
            OutboxStatus::from_str("dead_letter"),
            OutboxStatus::DeadLetter
        );
        assert_eq!(OutboxStatus::from_str("unknown"), OutboxStatus::Pending);
    }

    #[test]
    fn outbox_event_with_metadata_builder() {
        let corr_id = Uuid::new_v4();
        let cause_id = Uuid::new_v4();
        let event = OutboxEvent::new(
            Uuid::new_v4(),
            "user_registered",
            serde_json::json!({"user_id": "123"}),
        )
        .with_metadata(2, corr_id, Some(cause_id), "custom-producer");

        assert_eq!(event.version, 2);
        assert_eq!(event.correlation_id, Some(corr_id));
        assert_eq!(event.causation_id, Some(cause_id));
        assert_eq!(event.producer, "custom-producer");
    }

    #[test]
    fn outbox_event_serialises() {
        let event = OutboxEvent::new(
            Uuid::new_v4(),
            "payment_settled",
            serde_json::json!({"amount": 1000}),
        );
        let json = serde_json::to_string(&event).expect("serialise");
        assert!(json.contains("payment_settled"));
        assert!(json.contains("pending"));
    }

    #[tokio::test]
    async fn test_in_memory_outbox_repository_workflow() {
        let repo = InMemoryOutboxRepository::default();

        let event1 = OutboxEvent::new(
            Uuid::new_v4(),
            "payment_created",
            serde_json::json!({"amount": 500}),
        );
        let event2 = OutboxEvent::new(
            Uuid::new_v4(),
            "payment_created",
            serde_json::json!({"amount": 1000}),
        );

        // Store events in memory
        repo.events.lock().unwrap().push(event1.clone());
        repo.events.lock().unwrap().push(event2.clone());

        // Fetch pending
        let pending = repo.fetch_pending(10).await.unwrap();
        assert_eq!(pending.len(), 2);

        // Mark event1 published
        repo.mark_published(event1.id).await.unwrap();

        let pending_after_pub = repo.fetch_pending(10).await.unwrap();
        assert_eq!(pending_after_pub.len(), 1);
        assert_eq!(pending_after_pub[0].id, event2.id);

        // Retry event2 up to max_retries (default 5)
        for _ in 0..4 {
            repo.mark_retry_or_fail(event2.id, 5).await.unwrap();
        }
        let pending_retry = repo.fetch_pending(10).await.unwrap();
        assert_eq!(pending_retry.len(), 1);

        // 5th retry pushes it to DeadLetter
        repo.mark_retry_or_fail(event2.id, 5).await.unwrap();
        let pending_final = repo.fetch_pending(10).await.unwrap();
        assert_eq!(pending_final.len(), 0);
    }
}
