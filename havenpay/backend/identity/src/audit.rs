//! Audit log module — port (trait) and Postgres adapter for tamper-evident security event logging.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{domain::user::UserId, repository::user_repo::RepositoryError};

/// Types of security audit events.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditEventKind {
    UserCreated,
    LoginSuccess,
    LoginFailure,
    DeviceRegistered,
    DeviceRevoked,
    SessionRevoked,
    PasswordChanged,
    RoleChanged,
}

impl AuditEventKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::UserCreated => "user_created",
            Self::LoginSuccess => "login_success",
            Self::LoginFailure => "login_failure",
            Self::DeviceRegistered => "device_registered",
            Self::DeviceRevoked => "device_revoked",
            Self::SessionRevoked => "session_revoked",
            Self::PasswordChanged => "password_changed",
            Self::RoleChanged => "role_changed",
        }
    }
}

/// An audit event record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditRecord {
    pub id: Uuid,
    pub actor_id: Option<UserId>,
    pub action: String,
    pub resource: Option<String>,
    pub details: Option<serde_json::Value>,
    pub ip_address: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl AuditRecord {
    pub fn new(
        actor_id: Option<UserId>,
        event: AuditEventKind,
        resource: Option<String>,
        details: Option<serde_json::Value>,
        ip_address: Option<String>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            actor_id,
            action: event.as_str().to_string(),
            resource,
            details,
            ip_address,
            created_at: chrono::Utc::now(),
        }
    }
}

/// Port: audit logging operations.
#[async_trait]
pub trait AuditRepository: Send + Sync {
    async fn record(&self, entry: &AuditRecord) -> Result<(), RepositoryError>;
    async fn list(
        &self,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<AuditRecord>, RepositoryError>;
}

/// Postgres implementation of `AuditRepository`.
pub struct PgAuditRepository {
    pool: PgPool,
}

impl PgAuditRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl AuditRepository for PgAuditRepository {
    async fn record(&self, entry: &AuditRecord) -> Result<(), RepositoryError> {
        let actor = entry.actor_id.map(|u| u.0);
        let ip_str = entry.ip_address.as_deref();

        sqlx::query(
            r#"
            INSERT INTO audit_logs (id, actor_id, action, resource, details, ip_address, created_at)
            VALUES ($1, $2, $3, $4, $5, $6::inet, $7)
            "#,
        )
        .bind(entry.id)
        .bind(actor)
        .bind(&entry.action)
        .bind(&entry.resource)
        .bind(&entry.details)
        .bind(ip_str)
        .bind(entry.created_at)
        .execute(&self.pool)
        .await
        .map_err(RepositoryError::Database)?;

        Ok(())
    }

    async fn list(
        &self,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<AuditRecord>, RepositoryError> {
        #[derive(sqlx::FromRow)]
        struct Row {
            id: Uuid,
            actor_id: Option<Uuid>,
            action: String,
            resource: Option<String>,
            details: Option<serde_json::Value>,
            ip_address: Option<String>,
            created_at: chrono::DateTime<chrono::Utc>,
        }

        let rows = sqlx::query_as::<_, Row>(
            r#"
            SELECT
                id, actor_id, action, resource, details,
                host(ip_address) as ip_address,
                created_at
            FROM audit_logs
            ORDER BY created_at DESC
            LIMIT $1 OFFSET $2
            "#,
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(RepositoryError::Database)?;

        Ok(rows
            .into_iter()
            .map(|r| AuditRecord {
                id: r.id,
                actor_id: r.actor_id.map(UserId),
                action: r.action,
                resource: r.resource,
                details: r.details,
                ip_address: r.ip_address,
                created_at: r.created_at,
            })
            .collect())
    }
}
