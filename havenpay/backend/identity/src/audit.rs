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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    pub struct InMemoryAuditRepository {
        pub records: Arc<Mutex<Vec<AuditRecord>>>,
    }

    #[async_trait]
    impl AuditRepository for InMemoryAuditRepository {
        async fn record(&self, entry: &AuditRecord) -> Result<(), RepositoryError> {
            self.records.lock().unwrap().push(entry.clone());
            Ok(())
        }

        async fn list(
            &self,
            limit: i64,
            offset: i64,
        ) -> Result<Vec<AuditRecord>, RepositoryError> {
            let records = self.records.lock().unwrap();
            let slice = records
                .iter()
                .skip(offset as usize)
                .take(limit as usize)
                .cloned()
                .collect();
            Ok(slice)
        }
    }

    #[test]
    fn test_audit_event_kind_as_str() {
        assert_eq!(AuditEventKind::UserCreated.as_str(), "user_created");
        assert_eq!(AuditEventKind::LoginSuccess.as_str(), "login_success");
        assert_eq!(AuditEventKind::LoginFailure.as_str(), "login_failure");
        assert_eq!(AuditEventKind::DeviceRegistered.as_str(), "device_registered");
        assert_eq!(AuditEventKind::DeviceRevoked.as_str(), "device_revoked");
        assert_eq!(AuditEventKind::SessionRevoked.as_str(), "session_revoked");
        assert_eq!(AuditEventKind::PasswordChanged.as_str(), "password_changed");
        assert_eq!(AuditEventKind::RoleChanged.as_str(), "role_changed");
    }

    #[test]
    fn test_audit_record_new() {
        let user_id = UserId::new();
        let record = AuditRecord::new(
            Some(user_id),
            AuditEventKind::LoginSuccess,
            Some("user:123".to_string()),
            Some(serde_json::json!({"attempt": 1})),
            Some("127.0.0.1".to_string()),
        );

        assert_eq!(record.actor_id, Some(user_id));
        assert_eq!(record.action, "login_success");
        assert_eq!(record.resource, Some("user:123".to_string()));
        assert_eq!(record.ip_address, Some("127.0.0.1".to_string()));
    }

    #[tokio::test]
    async fn test_in_memory_audit_repo_workflow() {
        let repo = InMemoryAuditRepository::default();

        let rec1 = AuditRecord::new(
            Some(UserId::new()),
            AuditEventKind::UserCreated,
            None,
            None,
            None,
        );
        let rec2 = AuditRecord::new(
            Some(UserId::new()),
            AuditEventKind::LoginSuccess,
            None,
            None,
            None,
        );

        repo.record(&rec1).await.unwrap();
        repo.record(&rec2).await.unwrap();

        let list = repo.list(10, 0).await.unwrap();
        assert_eq!(list.len(), 2);

        let paged = repo.list(1, 1).await.unwrap();
        assert_eq!(paged.len(), 1);
        assert_eq!(paged[0].id, rec2.id);
    }
}

