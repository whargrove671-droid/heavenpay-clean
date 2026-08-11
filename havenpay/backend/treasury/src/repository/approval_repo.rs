// Copyright (c) 2026 HavenPay Technologies Limited

//! Multi-sig approval repository — port (trait) and Postgres adapter.

use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    domain::approval::{ApprovalRequest, ApprovalRequestId, ApprovalStatus},
    repository::policy_repo::TreasuryRepositoryError,
};

/// Port: approval request persistence operations.
#[async_trait]
pub trait ApprovalRepository: Send + Sync {
    async fn create(&self, request: &ApprovalRequest) -> Result<(), TreasuryRepositoryError>;
    async fn find_by_id(
        &self,
        id: ApprovalRequestId,
    ) -> Result<ApprovalRequest, TreasuryRepositoryError>;
    async fn list_pending(&self) -> Result<Vec<ApprovalRequest>, TreasuryRepositoryError>;
    async fn add_signature(
        &self,
        request_id: ApprovalRequestId,
        admin_id: Uuid,
    ) -> Result<ApprovalRequest, TreasuryRepositoryError>;
}

pub struct PgApprovalRepository {
    pool: PgPool,
}

impl PgApprovalRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct ApprovalRequestRow {
    id: Uuid,
    requester_id: Uuid,
    action_type: String,
    payload_json: serde_json::Value,
    required_approvals: i32,
    current_approvals: i32,
    status: String,
    created_at: chrono::DateTime<chrono::Utc>,
    expires_at: chrono::DateTime<chrono::Utc>,
}

impl TryFrom<ApprovalRequestRow> for ApprovalRequest {
    type Error = TreasuryRepositoryError;

    fn try_from(row: ApprovalRequestRow) -> Result<Self, Self::Error> {
        let status = match row.status.as_str() {
            "pending" => ApprovalStatus::Pending,
            "approved" => ApprovalStatus::Approved,
            "rejected" => ApprovalStatus::Rejected,
            "expired" => ApprovalStatus::Expired,
            other => {
                return Err(TreasuryRepositoryError::Database(sqlx::Error::Decode(
                    format!("unknown approval status: {other}").into(),
                )))
            }
        };

        Ok(ApprovalRequest {
            id: ApprovalRequestId(row.id),
            requester_id: row.requester_id,
            action_type: row.action_type,
            payload_json: row.payload_json,
            required_approvals: row.required_approvals as u32,
            current_approvals: row.current_approvals as u32,
            status,
            created_at: row.created_at,
            expires_at: row.expires_at,
        })
    }
}

#[async_trait]
impl ApprovalRepository for PgApprovalRepository {
    async fn create(&self, request: &ApprovalRequest) -> Result<(), TreasuryRepositoryError> {
        sqlx::query(
            r#"
            INSERT INTO approval_requests (id, requester_id, action_type, payload_json, required_approvals, current_approvals, status, created_at, expires_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            "#,
        )
        .bind(request.id.0)
        .bind(request.requester_id)
        .bind(&request.action_type)
        .bind(&request.payload_json)
        .bind(request.required_approvals as i32)
        .bind(request.current_approvals as i32)
        .bind(request.status.as_str())
        .bind(request.created_at)
        .bind(request.expires_at)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn find_by_id(
        &self,
        id: ApprovalRequestId,
    ) -> Result<ApprovalRequest, TreasuryRepositoryError> {
        let row = sqlx::query_as::<_, ApprovalRequestRow>(
            r#"
            SELECT id, requester_id, action_type, payload_json, required_approvals, current_approvals, status, created_at, expires_at
            FROM approval_requests
            WHERE id = $1
            "#,
        )
        .bind(id.0)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(TreasuryRepositoryError::NotFound)?;

        row.try_into()
    }

    async fn list_pending(&self) -> Result<Vec<ApprovalRequest>, TreasuryRepositoryError> {
        let rows = sqlx::query_as::<_, ApprovalRequestRow>(
            r#"
            SELECT id, requester_id, action_type, payload_json, required_approvals, current_approvals, status, created_at, expires_at
            FROM approval_requests
            WHERE status = 'pending'
            ORDER BY created_at ASC
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(|r| r.try_into()).collect()
    }

    async fn add_signature(
        &self,
        request_id: ApprovalRequestId,
        admin_id: Uuid,
    ) -> Result<ApprovalRequest, TreasuryRepositoryError> {
        let mut tx = self.pool.begin().await?;

        // Insert signature
        sqlx::query(
            r#"
            INSERT INTO approval_signatures (request_id, admin_id)
            VALUES ($1, $2)
            "#,
        )
        .bind(request_id.0)
        .bind(admin_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref db_err) if db_err.is_unique_violation() => {
                TreasuryRepositoryError::Conflict(
                    "admin already signed this approval request".to_string(),
                )
            }
            other => TreasuryRepositoryError::Database(other),
        })?;

        // Update current approvals count & check status transition
        let row = sqlx::query_as::<_, ApprovalRequestRow>(
            r#"
            UPDATE approval_requests
            SET current_approvals = current_approvals + 1,
                status = CASE WHEN current_approvals + 1 >= required_approvals THEN 'approved' ELSE status END
            WHERE id = $1 AND status = 'pending'
            RETURNING id, requester_id, action_type, payload_json, required_approvals, current_approvals, status, created_at, expires_at
            "#,
        )
        .bind(request_id.0)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(TreasuryRepositoryError::NotFound)?;

        tx.commit().await?;

        row.try_into()
    }
}
