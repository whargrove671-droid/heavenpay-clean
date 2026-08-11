// Copyright (c) 2026 HavenPay Technologies Limited

//! WebAuthn Credential repository — port (trait) and Postgres adapter.

use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

use super::user_repo::RepositoryError;
use crate::{domain::user::UserId, webauthn::StoredCredential};

/// Port: credential persistence operations.
#[async_trait]
pub trait CredentialRepository: Send + Sync {
    async fn save(&self, credential: &StoredCredential) -> Result<(), RepositoryError>;
    async fn find_by_user_id(
        &self,
        user_id: UserId,
    ) -> Result<Vec<StoredCredential>, RepositoryError>;
    async fn find_by_credential_id(
        &self,
        credential_id: &str,
    ) -> Result<StoredCredential, RepositoryError>;
    async fn update_passkey(
        &self,
        credential_id: &str,
        passkey_json: &str,
    ) -> Result<(), RepositoryError>;
}

#[derive(sqlx::FromRow)]
struct CredentialRow {
    id: Uuid,
    user_id: Uuid,
    credential_id: String,
    public_key: String,
    created_at: chrono::DateTime<chrono::Utc>,
    last_used_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Postgres implementation of `CredentialRepository`.
pub struct PgCredentialRepository {
    pool: PgPool,
}

impl PgCredentialRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CredentialRepository for PgCredentialRepository {
    async fn save(&self, credential: &StoredCredential) -> Result<(), RepositoryError> {
        sqlx::query(
            r#"
            INSERT INTO webauthn_credentials (id, user_id, credential_id, public_key, created_at, last_used_at)
            VALUES ($1, $2, $3, $4, $5, $6)
            ON CONFLICT (credential_id) DO UPDATE
            SET public_key = EXCLUDED.public_key,
                last_used_at = EXCLUDED.last_used_at
            "#,
        )
        .bind(credential.id)
        .bind(credential.user_id.0)
        .bind(&credential.credential_id)
        .bind(&credential.passkey_json)
        .bind(credential.created_at)
        .bind(credential.last_used_at)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn find_by_user_id(
        &self,
        user_id: UserId,
    ) -> Result<Vec<StoredCredential>, RepositoryError> {
        let rows = sqlx::query_as::<_, CredentialRow>(
            r#"
            SELECT id, user_id, credential_id, public_key, created_at, last_used_at
            FROM webauthn_credentials
            WHERE user_id = $1
            "#,
        )
        .bind(user_id.0)
        .fetch_all(&self.pool)
        .await?;

        let creds = rows
            .into_iter()
            .map(|row| StoredCredential {
                id: row.id,
                user_id: UserId(row.user_id),
                credential_id: row.credential_id,
                passkey_json: row.public_key,
                created_at: row.created_at,
                last_used_at: row.last_used_at,
            })
            .collect();

        Ok(creds)
    }

    async fn find_by_credential_id(
        &self,
        credential_id: &str,
    ) -> Result<StoredCredential, RepositoryError> {
        let row = sqlx::query_as::<_, CredentialRow>(
            r#"
            SELECT id, user_id, credential_id, public_key, created_at, last_used_at
            FROM webauthn_credentials
            WHERE credential_id = $1
            "#,
        )
        .bind(credential_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(RepositoryError::NotFound)?;

        Ok(StoredCredential {
            id: row.id,
            user_id: UserId(row.user_id),
            credential_id: row.credential_id,
            passkey_json: row.public_key,
            created_at: row.created_at,
            last_used_at: row.last_used_at,
        })
    }

    async fn update_passkey(
        &self,
        credential_id: &str,
        passkey_json: &str,
    ) -> Result<(), RepositoryError> {
        sqlx::query(
            r#"
            UPDATE webauthn_credentials
            SET public_key = $1, last_used_at = NOW()
            WHERE credential_id = $2
            "#,
        )
        .bind(passkey_json)
        .bind(credential_id)
        .execute(&self.pool)
        .await?;

        Ok(())
    }
}
