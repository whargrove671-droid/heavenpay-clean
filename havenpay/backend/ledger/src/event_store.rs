// Copyright (c) 2026 HavenPay Technologies Limited

//! Persistent Append-Only Event Store.
//!
//! Every domain state change is recorded as an immutable event in
//! `event_store`.  Events can be replayed to reconstruct aggregate
//! state deterministically, enabling full auditability and CQRS
//! read-model rebuilds.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use async_trait::async_trait;
use sqlx::Row;

// ── Data model ───────────────────────────────────────────────────────────

/// A single stored event in the append-only log.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredEvent {
    pub id: Uuid,
    pub sequence_number: i64,
    pub aggregate_type: String,
    pub aggregate_id: Uuid,
    pub event_type: String,
    pub event_version: i32,
    pub payload: serde_json::Value,
    pub metadata: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

impl StoredEvent {
    /// Create a new event to be appended.  `sequence_number` is assigned
    /// by the database (BIGSERIAL), so we use 0 as placeholder.
    pub fn new(
        aggregate_type: &str,
        aggregate_id: Uuid,
        event_type: &str,
        payload: serde_json::Value,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            sequence_number: 0, // assigned by database
            aggregate_type: aggregate_type.to_string(),
            aggregate_id,
            event_type: event_type.to_string(),
            event_version: 1,
            payload,
            metadata: serde_json::json!({}),
            created_at: Utc::now(),
        }
    }

    /// Attach metadata (e.g. user_id, correlation_id, trace context).
    pub fn with_metadata(mut self, metadata: serde_json::Value) -> Self {
        self.metadata = metadata;
        self
    }
}

// ── Repository trait ─────────────────────────────────────────────────────

/// Append-only event store persistence abstraction.
#[async_trait]
pub trait EventStoreRepository: Send + Sync {
    /// Append an event.  Can be called inside an existing SQL transaction
    /// for atomicity with ledger writes.
    async fn append(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        event: &StoredEvent,
    ) -> Result<i64, havenpay_common::repository::CommonRepositoryError>;

    /// Load all events for a specific aggregate, ordered by sequence number.
    async fn load_events(
        &self,
        aggregate_type: &str,
        aggregate_id: Uuid,
    ) -> Result<Vec<StoredEvent>, havenpay_common::repository::CommonRepositoryError>;

    /// Load events for an aggregate starting after a given sequence number.
    /// Useful for incremental projection updates.
    async fn load_events_after(
        &self,
        aggregate_type: &str,
        aggregate_id: Uuid,
        after_sequence: i64,
    ) -> Result<Vec<StoredEvent>, havenpay_common::repository::CommonRepositoryError>;

    /// Load all events across all aggregates from a global position.
    /// Used for full system replay and cross-aggregate projections.
    async fn load_all_events_after(
        &self,
        after_sequence: i64,
        batch_size: i64,
    ) -> Result<Vec<StoredEvent>, havenpay_common::repository::CommonRepositoryError>;
}

// ── PostgreSQL implementation ────────────────────────────────────────────

/// PostgreSQL-backed persistent event store.
#[derive(Clone)]
pub struct PgEventStoreRepository {
    pool: sqlx::PgPool,
}

impl PgEventStoreRepository {
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl EventStoreRepository for PgEventStoreRepository {
    async fn append(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        event: &StoredEvent,
    ) -> Result<i64, havenpay_common::repository::CommonRepositoryError> {
        let row = sqlx::query(
            r#"
            INSERT INTO event_store (id, aggregate_type, aggregate_id, event_type, event_version, payload, metadata, created_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            RETURNING sequence_number
            "#,
        )
        .bind(event.id)
        .bind(&event.aggregate_type)
        .bind(event.aggregate_id)
        .bind(&event.event_type)
        .bind(event.event_version)
        .bind(&event.payload)
        .bind(&event.metadata)
        .bind(event.created_at)
        .fetch_one(&mut **tx)
        .await?;

        let seq: i64 = row.get("sequence_number");
        Ok(seq)
    }

    async fn load_events(
        &self,
        aggregate_type: &str,
        aggregate_id: Uuid,
    ) -> Result<Vec<StoredEvent>, havenpay_common::repository::CommonRepositoryError> {
        let rows = sqlx::query(
            r#"
            SELECT id, sequence_number, aggregate_type, aggregate_id,
                   event_type, event_version, payload, metadata, created_at
            FROM event_store
            WHERE aggregate_type = $1 AND aggregate_id = $2
            ORDER BY sequence_number ASC
            "#,
        )
        .bind(aggregate_type)
        .bind(aggregate_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.into_iter().map(row_to_stored_event).collect())
    }

    async fn load_events_after(
        &self,
        aggregate_type: &str,
        aggregate_id: Uuid,
        after_sequence: i64,
    ) -> Result<Vec<StoredEvent>, havenpay_common::repository::CommonRepositoryError> {
        let rows = sqlx::query(
            r#"
            SELECT id, sequence_number, aggregate_type, aggregate_id,
                   event_type, event_version, payload, metadata, created_at
            FROM event_store
            WHERE aggregate_type = $1 AND aggregate_id = $2 AND sequence_number > $3
            ORDER BY sequence_number ASC
            "#,
        )
        .bind(aggregate_type)
        .bind(aggregate_id)
        .bind(after_sequence)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.into_iter().map(row_to_stored_event).collect())
    }

    async fn load_all_events_after(
        &self,
        after_sequence: i64,
        batch_size: i64,
    ) -> Result<Vec<StoredEvent>, havenpay_common::repository::CommonRepositoryError> {
        let rows = sqlx::query(
            r#"
            SELECT id, sequence_number, aggregate_type, aggregate_id,
                   event_type, event_version, payload, metadata, created_at
            FROM event_store
            WHERE sequence_number > $1
            ORDER BY sequence_number ASC
            LIMIT $2
            "#,
        )
        .bind(after_sequence)
        .bind(batch_size)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.into_iter().map(row_to_stored_event).collect())
    }
}

fn row_to_stored_event(r: sqlx::postgres::PgRow) -> StoredEvent {
    StoredEvent {
        id: r.get("id"),
        sequence_number: r.get("sequence_number"),
        aggregate_type: r.get("aggregate_type"),
        aggregate_id: r.get("aggregate_id"),
        event_type: r.get("event_type"),
        event_version: r.get("event_version"),
        payload: r.get("payload"),
        metadata: r.get("metadata"),
        created_at: r.get("created_at"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_event_new_defaults() {
        let event = StoredEvent::new(
            "account",
            Uuid::new_v4(),
            "journal_entry_posted",
            serde_json::json!({"entry_id": "abc"}),
        );
        assert_eq!(event.sequence_number, 0);
        assert_eq!(event.event_version, 1);
        assert_eq!(event.aggregate_type, "account");
        assert_eq!(event.event_type, "journal_entry_posted");
        assert_eq!(event.metadata, serde_json::json!({}));
    }

    #[test]
    fn stored_event_with_metadata() {
        let event = StoredEvent::new(
            "account",
            Uuid::new_v4(),
            "deposit",
            serde_json::json!({"amount": 500}),
        )
        .with_metadata(serde_json::json!({"user_id": "u-123", "trace_id": "t-456"}));

        assert!(event.metadata.get("user_id").is_some());
        assert!(event.metadata.get("trace_id").is_some());
    }

    #[test]
    fn stored_event_serialises() {
        let event = StoredEvent::new(
            "account",
            Uuid::new_v4(),
            "payment_settled",
            serde_json::json!({"amount": 1000}),
        );
        let json = serde_json::to_string(&event).expect("serialise");
        assert!(json.contains("payment_settled"));
        assert!(json.contains("account"));
    }
}
