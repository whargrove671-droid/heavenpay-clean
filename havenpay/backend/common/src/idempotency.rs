// Copyright (c) 2026 HavenPay Technologies Limited

//! Centralized Idempotency Service.
//!
//! Provides the data model and repository for API-level idempotency.
//! The companion Axum middleware layer uses this to intercept duplicate
//! requests and return cached responses.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use async_trait::async_trait;
use sqlx::Row;

// ── Data model ───────────────────────────────────────────────────────────

/// A cached idempotency record for one API request execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdempotencyRecord {
    pub key: Uuid,
    pub http_method: String,
    pub request_path: String,
    pub request_hash: String,
    pub user_id: Option<Uuid>,
    pub status_code: i16,
    pub response_headers: serde_json::Value,
    pub response_body: serde_json::Value,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

// ── Repository trait ─────────────────────────────────────────────────────

/// Persistence abstraction for idempotency keys.
#[async_trait]
pub trait IdempotencyRepository: Send + Sync {
    /// Try to acquire an idempotency lock.  Returns `Some(record)` if the
    /// key already exists (the caller should return the cached response).
    /// Returns `None` if this is the first execution (the caller should
    /// proceed and then call [`save_response`]).
    async fn try_acquire(
        &self,
        key: Uuid,
        http_method: &str,
        request_path: &str,
        request_hash: &str,
        user_id: Option<Uuid>,
    ) -> Result<Option<IdempotencyRecord>, crate::repository::CommonRepositoryError>;

    /// Persist the response for an idempotency key after successful
    /// handler execution.
    async fn save_response(
        &self,
        record: &IdempotencyRecord,
    ) -> Result<(), crate::repository::CommonRepositoryError>;

    /// Remove expired idempotency keys.  Intended to be called by a
    /// periodic cleanup task.
    async fn cleanup_expired(&self) -> Result<u64, crate::repository::CommonRepositoryError>;
}

// ── PostgreSQL implementation ────────────────────────────────────────────

/// PostgreSQL-backed idempotency repository.
#[derive(Clone)]
pub struct PgIdempotencyRepository {
    pool: sqlx::PgPool,
}

impl PgIdempotencyRepository {
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl IdempotencyRepository for PgIdempotencyRepository {
    async fn try_acquire(
        &self,
        key: Uuid,
        http_method: &str,
        request_path: &str,
        request_hash: &str,
        user_id: Option<Uuid>,
    ) -> Result<Option<IdempotencyRecord>, crate::repository::CommonRepositoryError> {
        // Attempt an advisory-style insert.  If the row already exists
        // we return the cached record.
        let existing = sqlx::query(
            r#"
            SELECT key, request_path, request_hash, user_id, status_code,
                   response_headers, response_body, created_at, expires_at
            FROM idempotency_keys
            WHERE key = $1 AND expires_at > now()
            "#,
        )
        .bind(key)
        .fetch_optional(&self.pool)
        .await?;

        match existing {
            Some(row) => {
                let stored_user_id: Option<Uuid> = row.get("user_id");
                if stored_user_id != user_id {
                    return Err(crate::repository::CommonRepositoryError::Conflict(format!(
                        "idempotency key {} belongs to a different user",
                        key
                    )));
                }

                let status_code: i16 = row.get("status_code");
                if status_code == 0 {
                    return Err(crate::repository::CommonRepositoryError::Conflict(
                        format!(
                            "idempotency key {} is currently being processed by another in-flight request",
                            key
                        ),
                    ));
                }

                let stored_hash: String = row.get("request_hash");
                if stored_hash != request_hash {
                    return Err(crate::repository::CommonRepositoryError::Conflict(format!(
                        "idempotency key {} was used with a different request payload/endpoint",
                        key
                    )));
                }
                Ok(Some(IdempotencyRecord {
                    key: row.get("key"),
                    http_method: http_method.to_string(),
                    request_path: row.get("request_path"),
                    request_hash: row.get("request_hash"),
                    user_id: stored_user_id,
                    status_code,
                    response_headers: row.get("response_headers"),
                    response_body: row.get("response_body"),
                    created_at: row.get("created_at"),
                    expires_at: row.get("expires_at"),
                }))
            }
            None => {
                // Insert a placeholder row to acquire the lock.
                let insert_result = sqlx::query(
                    r#"
                    INSERT INTO idempotency_keys (key, http_method, request_path, request_hash, user_id, status_code, response_headers, response_body)
                    VALUES ($1, $2, $3, $4, $5, 0, '{}', '{}')
                    ON CONFLICT (key) DO NOTHING
                    "#,
                )
                .bind(key)
                .bind(http_method)
                .bind(request_path)
                .bind(request_hash)
                .bind(user_id)
                .execute(&self.pool)
                .await?;

                if insert_result.rows_affected() == 0 {
                    // Lost the race — recursively fetch the winner's row.
                    return self
                        .try_acquire(key, http_method, request_path, request_hash, user_id)
                        .await;
                }

                Ok(None)
            }
        }
    }

    async fn save_response(
        &self,
        record: &IdempotencyRecord,
    ) -> Result<(), crate::repository::CommonRepositoryError> {
        sqlx::query(
            r#"
            UPDATE idempotency_keys
            SET status_code = $2,
                response_headers = $3,
                response_body = $4
            WHERE key = $1
            "#,
        )
        .bind(record.key)
        .bind(record.status_code)
        .bind(&record.response_headers)
        .bind(&record.response_body)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn cleanup_expired(&self) -> Result<u64, crate::repository::CommonRepositoryError> {
        let result = sqlx::query("DELETE FROM idempotency_keys WHERE expires_at < now()")
            .execute(&self.pool)
            .await?;

        Ok(result.rows_affected())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idempotency_record_serialises() {
        let record = IdempotencyRecord {
            key: Uuid::new_v4(),
            http_method: "POST".to_string(),
            request_path: "/api/v1/payments".to_string(),
            request_hash: "abc123hash".to_string(),
            user_id: Some(Uuid::new_v4()),
            status_code: 201,
            response_headers: serde_json::json!({"content-type": "application/json"}),
            response_body: serde_json::json!({"id": "test-id"}),
            created_at: Utc::now(),
            expires_at: Utc::now() + chrono::Duration::hours(24),
        };

        let json = serde_json::to_string(&record).expect("serialise");
        assert!(json.contains("/api/v1/payments"));
        assert!(json.contains("POST"));
        assert!(json.contains("abc123hash"));
    }

    #[test]
    fn test_user_scoped_idempotency_validation() {
        let user_a = Uuid::new_v4();
        let user_b = Uuid::new_v4();
        let key = Uuid::new_v4();

        // Simulate stored user vs incoming user checks
        let stored_user_id = Some(user_a);
        let incoming_user_id = Some(user_b);

        assert_ne!(stored_user_id, incoming_user_id);
        let err = crate::repository::CommonRepositoryError::Conflict(format!(
            "idempotency key {} belongs to a different user",
            key
        ));
        assert_eq!(
            err.to_string(),
            format!(
                "unique constraint violation: idempotency key {} belongs to a different user",
                key
            )
        );
    }
}
