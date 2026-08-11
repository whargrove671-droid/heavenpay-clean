// Copyright (c) 2026 HavenPay Technologies Limited

//! Session repository — port (trait) and Postgres adapter.

use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::{
    device::DeviceId,
    session::{Session, SessionId},
    user::UserId,
};
use crate::repository::user_repo::RepositoryError;

/// Port: session persistence operations.
#[async_trait]
pub trait SessionRepository: Send + Sync {
    async fn create(&self, session: &Session) -> Result<(), RepositoryError>;
    async fn find_by_token_hash(&self, token_hash: &str) -> Result<Session, RepositoryError>;
    async fn find_by_id(&self, id: SessionId) -> Result<Session, RepositoryError>;
    async fn revoke(&self, id: SessionId) -> Result<(), RepositoryError>;
    async fn revoke_all_for_user(&self, user_id: UserId) -> Result<u64, RepositoryError>;
}

// ============================================================================
// Postgres adapter
// ============================================================================

#[derive(sqlx::FromRow)]
struct SessionRow {
    id: Uuid,
    user_id: Uuid,
    device_id: Option<Uuid>,
    refresh_token_hash: Option<String>,
    expires_at: chrono::DateTime<chrono::Utc>,
    revoked: bool,
    ip_address: Option<String>,
    user_agent: Option<String>,
    created_at: chrono::DateTime<chrono::Utc>,
}

impl From<SessionRow> for Session {
    fn from(row: SessionRow) -> Self {
        Session {
            id: SessionId(row.id),
            user_id: UserId(row.user_id),
            device_id: row.device_id.map(DeviceId),
            token_hash: row.refresh_token_hash.unwrap_or_default(),
            expires_at: row.expires_at,
            revoked: row.revoked,
            ip_address: row.ip_address,
            user_agent: row.user_agent,
            created_at: row.created_at,
        }
    }
}

/// Postgres implementation of `SessionRepository`.
pub struct PgSessionRepository {
    pool: PgPool,
}

impl PgSessionRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SessionRepository for PgSessionRepository {
    async fn create(&self, session: &Session) -> Result<(), RepositoryError> {
        let ip_str = session.ip_address.as_deref();

        sqlx::query(
            r#"
            INSERT INTO sessions (
                id, user_id, device_id, refresh_token_hash,
                expires_at, revoked, ip_address, user_agent, created_at
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7::inet, $8, $9)
            "#,
        )
        .bind(session.id.0)
        .bind(session.user_id.0)
        .bind(session.device_id.map(|d| d.0))
        .bind(&session.token_hash)
        .bind(session.expires_at)
        .bind(session.revoked)
        .bind(ip_str)
        .bind(&session.user_agent)
        .bind(session.created_at)
        .execute(&self.pool)
        .await
        .map_err(RepositoryError::Database)?;

        Ok(())
    }

    async fn find_by_token_hash(&self, token_hash: &str) -> Result<Session, RepositoryError> {
        let row = sqlx::query_as::<_, SessionRow>(
            r#"
            SELECT
                id, user_id, device_id, refresh_token_hash,
                expires_at, revoked,
                host(ip_address) as ip_address,
                user_agent, created_at
            FROM sessions
            WHERE refresh_token_hash = $1
              AND revoked = false
              AND expires_at > NOW()
            "#,
        )
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(RepositoryError::NotFound)?;

        Ok(row.into())
    }

    async fn find_by_id(&self, id: SessionId) -> Result<Session, RepositoryError> {
        let row = sqlx::query_as::<_, SessionRow>(
            r#"
            SELECT
                id, user_id, device_id, refresh_token_hash,
                expires_at, revoked,
                host(ip_address) as ip_address,
                user_agent, created_at
            FROM sessions
            WHERE id = $1
            "#,
        )
        .bind(id.0)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(RepositoryError::NotFound)?;

        Ok(row.into())
    }

    async fn revoke(&self, id: SessionId) -> Result<(), RepositoryError> {
        let rows_affected = sqlx::query(
            r#"
            UPDATE sessions SET revoked = true WHERE id = $1
            "#,
        )
        .bind(id.0)
        .execute(&self.pool)
        .await?
        .rows_affected();

        if rows_affected == 0 {
            return Err(RepositoryError::NotFound);
        }

        Ok(())
    }

    async fn revoke_all_for_user(&self, user_id: UserId) -> Result<u64, RepositoryError> {
        let rows_affected = sqlx::query(
            r#"
            UPDATE sessions
            SET revoked = true
            WHERE user_id = $1 AND revoked = false
            "#,
        )
        .bind(user_id.0)
        .execute(&self.pool)
        .await?
        .rows_affected();

        Ok(rows_affected)
    }
}
