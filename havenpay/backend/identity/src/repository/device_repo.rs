// Copyright (c) 2026 HavenPay Technologies Limited

//! Device repository — port (trait) and Postgres adapter.

use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::{
    device::{Device, DeviceId, DeviceStatus},
    user::UserId,
};
use crate::repository::user_repo::RepositoryError;

/// Port: device persistence operations.
#[async_trait]
pub trait DeviceRepository: Send + Sync {
    async fn create(&self, device: &Device) -> Result<(), RepositoryError>;
    async fn find_by_id(&self, id: DeviceId) -> Result<Device, RepositoryError>;
    async fn list_for_user(&self, user_id: UserId) -> Result<Vec<Device>, RepositoryError>;
    async fn activate(
        &self,
        id: DeviceId,
        aaguid: Option<String>,
        attestation_fmt: String,
    ) -> Result<(), RepositoryError>;
    async fn revoke(&self, id: DeviceId) -> Result<(), RepositoryError>;
    async fn record_use(&self, id: DeviceId) -> Result<(), RepositoryError>;
}

// ============================================================================
// Postgres adapter
// ============================================================================

#[derive(sqlx::FromRow)]
struct DeviceRow {
    id: Uuid,
    user_id: Uuid,
    name: String,
    status: String,
    aaguid: Option<String>,
    attestation_fmt: String,
    last_used_at: Option<chrono::DateTime<chrono::Utc>>,
    created_at: chrono::DateTime<chrono::Utc>,
    updated_at: chrono::DateTime<chrono::Utc>,
}

impl TryFrom<DeviceRow> for Device {
    type Error = RepositoryError;

    fn try_from(row: DeviceRow) -> Result<Self, Self::Error> {
        let status = match row.status.as_str() {
            "pending" => DeviceStatus::Pending,
            "active" => DeviceStatus::Active,
            "revoked" => DeviceStatus::Revoked,
            other => {
                return Err(RepositoryError::Database(sqlx::Error::Decode(
                    format!("unknown device status: {other}").into(),
                )))
            }
        };

        Ok(Device {
            id: DeviceId(row.id),
            user_id: UserId(row.user_id),
            name: row.name,
            status,
            aaguid: row.aaguid,
            attestation_fmt: row.attestation_fmt,
            last_used_at: row.last_used_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

/// Postgres implementation of `DeviceRepository`.
pub struct PgDeviceRepository {
    pool: PgPool,
}

impl PgDeviceRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl DeviceRepository for PgDeviceRepository {
    async fn create(&self, device: &Device) -> Result<(), RepositoryError> {
        sqlx::query(
            r#"
            INSERT INTO devices (id, user_id, name, status, aaguid, attestation_fmt, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            "#,
        )
        .bind(device.id.0)
        .bind(device.user_id.0)
        .bind(&device.name)
        .bind(device.status.as_str())
        .bind(&device.aaguid)
        .bind(&device.attestation_fmt)
        .bind(device.created_at)
        .bind(device.updated_at)
        .execute(&self.pool)
        .await
        .map_err(RepositoryError::Database)?;

        Ok(())
    }

    async fn find_by_id(&self, id: DeviceId) -> Result<Device, RepositoryError> {
        let row = sqlx::query_as::<_, DeviceRow>(
            r#"
            SELECT id, user_id, name, status, aaguid, attestation_fmt, last_used_at, created_at, updated_at
            FROM devices
            WHERE id = $1
            "#,
        )
        .bind(id.0)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(RepositoryError::NotFound)?;

        row.try_into()
    }

    async fn list_for_user(&self, user_id: UserId) -> Result<Vec<Device>, RepositoryError> {
        let rows = sqlx::query_as::<_, DeviceRow>(
            r#"
            SELECT id, user_id, name, status, aaguid, attestation_fmt, last_used_at, created_at, updated_at
            FROM devices
            WHERE user_id = $1
            ORDER BY created_at DESC
            "#,
        )
        .bind(user_id.0)
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(|r| r.try_into()).collect()
    }

    async fn activate(
        &self,
        id: DeviceId,
        aaguid: Option<String>,
        attestation_fmt: String,
    ) -> Result<(), RepositoryError> {
        let rows_affected = sqlx::query(
            r#"
            UPDATE devices
            SET status = 'active', aaguid = $1, attestation_fmt = $2, updated_at = now()
            WHERE id = $3
            "#,
        )
        .bind(&aaguid)
        .bind(&attestation_fmt)
        .bind(id.0)
        .execute(&self.pool)
        .await?
        .rows_affected();

        if rows_affected == 0 {
            return Err(RepositoryError::NotFound);
        }

        Ok(())
    }

    async fn revoke(&self, id: DeviceId) -> Result<(), RepositoryError> {
        let rows_affected = sqlx::query(
            r#"
            UPDATE devices
            SET status = 'revoked', updated_at = now()
            WHERE id = $1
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

    async fn record_use(&self, id: DeviceId) -> Result<(), RepositoryError> {
        sqlx::query(
            r#"
            UPDATE devices
            SET last_used_at = now(), updated_at = now()
            WHERE id = $1
            "#,
        )
        .bind(id.0)
        .execute(&self.pool)
        .await?;

        Ok(())
    }
}
