// Copyright (c) 2026 HavenPay Technologies Limited

//! User repository — port (trait) and Postgres adapter.

use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::{
    role::Role,
    user::{User, UserId, UserStatus},
};

/// Error type for repository operations.
#[derive(Debug, thiserror::Error)]
pub enum RepositoryError {
    #[error("record not found")]
    NotFound,
    #[error("unique constraint violation: {0}")]
    Conflict(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

/// Port: user persistence operations.
#[async_trait]
pub trait UserRepository: Send + Sync {
    async fn create(&self, user: &User) -> Result<(), RepositoryError>;
    async fn find_by_id(&self, id: UserId) -> Result<User, RepositoryError>;
    async fn update_status(&self, id: UserId, status: UserStatus) -> Result<(), RepositoryError>;
}

// ============================================================================
// Postgres adapter
// ============================================================================

/// Row type for reading users from Postgres.
#[derive(sqlx::FromRow)]
struct UserRow {
    id: Uuid,
    display_name: Option<String>,
    status: String,
    roles: serde_json::Value,
    mfa_method: Option<String>,
    created_at: chrono::DateTime<chrono::Utc>,
    updated_at: chrono::DateTime<chrono::Utc>,
}

impl TryFrom<UserRow> for User {
    type Error = RepositoryError;

    fn try_from(row: UserRow) -> Result<Self, Self::Error> {
        let status = match row.status.as_str() {
            "pending" => UserStatus::Pending,
            "active" => UserStatus::Active,
            "suspended" => UserStatus::Suspended,
            "deleted" => UserStatus::Deleted,
            other => {
                return Err(RepositoryError::Database(sqlx::Error::Decode(
                    format!("unknown user status: {other}").into(),
                )))
            }
        };

        let roles: Vec<Role> = serde_json::from_value(row.roles).map_err(|e| {
            RepositoryError::Database(sqlx::Error::Decode(
                format!("failed to parse roles: {e}").into(),
            ))
        })?;

        Ok(User {
            id: UserId(row.id),
            display_name: row.display_name,
            status,
            roles,
            mfa_method: row.mfa_method,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

/// Postgres implementation of `UserRepository`.
pub struct PgUserRepository {
    pool: PgPool,
}

impl PgUserRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl UserRepository for PgUserRepository {
    async fn create(&self, user: &User) -> Result<(), RepositoryError> {
        let roles = serde_json::to_value(&user.roles).map_err(|e| {
            RepositoryError::Database(sqlx::Error::Decode(
                format!("roles serialization error: {e}").into(),
            ))
        })?;

        sqlx::query(
            r#"
            INSERT INTO users (id, display_name, status, roles, mfa_method, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            "#,
        )
        .bind(user.id.0)
        .bind(&user.display_name)
        .bind(user.status.as_str())
        .bind(&roles)
        .bind(&user.mfa_method)
        .bind(user.created_at)
        .bind(user.updated_at)
        .execute(&self.pool)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(db_err) if db_err.is_unique_violation() => {
                RepositoryError::Conflict(db_err.message().to_string())
            }
            _ => RepositoryError::Database(e),
        })?;

        Ok(())
    }

    async fn find_by_id(&self, id: UserId) -> Result<User, RepositoryError> {
        let row = sqlx::query_as::<_, UserRow>(
            r#"
            SELECT id, display_name, status, roles, mfa_method, created_at, updated_at
            FROM users
            WHERE id = $1
            "#,
        )
        .bind(id.0)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(RepositoryError::NotFound)?;

        row.try_into()
    }

    async fn update_status(&self, id: UserId, status: UserStatus) -> Result<(), RepositoryError> {
        let rows_affected = sqlx::query(
            r#"
            UPDATE users
            SET status = $1, updated_at = now()
            WHERE id = $2
            "#,
        )
        .bind(status.as_str())
        .bind(id.0)
        .execute(&self.pool)
        .await?
        .rows_affected();

        if rows_affected == 0 {
            return Err(RepositoryError::NotFound);
        }

        Ok(())
    }
}
