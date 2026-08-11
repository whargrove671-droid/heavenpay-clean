// Copyright (c) 2026 HavenPay Technologies Limited

//! Challenge repository — port (trait) and Postgres adapter for WebAuthn ephemeral challenges.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use crate::repository::user_repo::RepositoryError;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ChallengeRecord {
    pub id: Uuid,
    pub user_id: Option<Uuid>,
    pub kind: String,
    pub challenge: String,
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[async_trait]
pub trait ChallengeRepository: Send + Sync {
    async fn save(
        &self,
        user_id: Option<Uuid>,
        kind: &str,
        challenge: &str,
        expires_in_secs: i64,
    ) -> Result<Uuid, RepositoryError>;

    async fn consume(&self, id: Uuid, kind: &str) -> Result<String, RepositoryError>;

    async fn consume_latest_by_user(
        &self,
        user_id: Uuid,
        kind: &str,
    ) -> Result<String, RepositoryError>;
}

/// Postgres adapter for `ChallengeRepository`.
pub struct PgChallengeRepository {
    pool: PgPool,
}

impl PgChallengeRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ChallengeRepository for PgChallengeRepository {
    async fn save(
        &self,
        user_id: Option<Uuid>,
        kind: &str,
        challenge: &str,
        expires_in_secs: i64,
    ) -> Result<Uuid, RepositoryError> {
        let id = Uuid::new_v4();
        let expires_at = Utc::now() + chrono::Duration::seconds(expires_in_secs);

        sqlx::query(
            r#"
            INSERT INTO webauthn_challenges (id, user_id, kind, challenge, expires_at, created_at)
            VALUES ($1, $2, $3, $4, $5, NOW())
            "#,
        )
        .bind(id)
        .bind(user_id)
        .bind(kind)
        .bind(challenge)
        .bind(expires_at)
        .execute(&self.pool)
        .await?;

        Ok(id)
    }

    async fn consume(&self, id: Uuid, kind: &str) -> Result<String, RepositoryError> {
        let rec = sqlx::query_as::<_, ChallengeRecord>(
            r#"
            DELETE FROM webauthn_challenges
            WHERE id = $1 AND kind = $2 AND expires_at > NOW()
            RETURNING id, user_id, kind, challenge, expires_at, created_at
            "#,
        )
        .bind(id)
        .bind(kind)
        .fetch_optional(&self.pool)
        .await?;

        rec.map(|r| r.challenge).ok_or(RepositoryError::NotFound)
    }

    async fn consume_latest_by_user(
        &self,
        user_id: Uuid,
        kind: &str,
    ) -> Result<String, RepositoryError> {
        let rec = sqlx::query_as::<_, ChallengeRecord>(
            r#"
            DELETE FROM webauthn_challenges
            WHERE id = (
                SELECT id FROM webauthn_challenges
                WHERE user_id = $1 AND kind = $2 AND expires_at > NOW()
                ORDER BY created_at DESC LIMIT 1
            )
            RETURNING id, user_id, kind, challenge, expires_at, created_at
            "#,
        )
        .bind(user_id)
        .bind(kind)
        .fetch_optional(&self.pool)
        .await?;

        rec.map(|r| r.challenge).ok_or(RepositoryError::NotFound)
    }
}
