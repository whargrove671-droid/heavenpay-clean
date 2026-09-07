//! Double-spend prevention repository (spent secret database).

use async_trait::async_trait;
use sqlx::PgPool;
use std::collections::HashSet;
use std::sync::Mutex;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SpentSecretError {
    #[error("token secret already spent (double-spend attempt detected): {0}")]
    AlreadySpent(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

#[async_trait]
pub trait SpentSecretRepository: Send + Sync {
    /// Mark a list of secrets as spent for a given keyset.
    /// MUST be atomic: if ANY secret is already spent, the whole batch fails and nothing is committed.
    async fn mark_spent(&self, secrets: &[(String, String, u64)]) -> Result<(), SpentSecretError>;

    /// Check if a secret is already spent.
    async fn is_spent(&self, secret: &str) -> Result<bool, SpentSecretError>;

    /// Filter a set of secrets, returning list of spent secrets.
    async fn check_spent(&self, secrets: &[String]) -> Result<Vec<String>, SpentSecretError>;

    /// Roll back spent status for a list of secrets if payment fails.
    async fn unmark_spent(&self, secrets: &[(String, String, u64)])
        -> Result<(), SpentSecretError>;
}

/// PostgreSQL implementation of `SpentSecretRepository`.
pub struct PgSpentSecretRepository {
    pool: PgPool,
}

impl PgSpentSecretRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SpentSecretRepository for PgSpentSecretRepository {
    async fn mark_spent(&self, secrets: &[(String, String, u64)]) -> Result<(), SpentSecretError> {
        if secrets.is_empty() {
            return Ok(());
        }

        let mut tx = self.pool.begin().await?;

        for (secret, keyset_id, amount) in secrets {
            let res = sqlx::query(
                r#"
                INSERT INTO ecash_spent_secrets (secret, keyset_id, amount)
                VALUES ($1, $2, $3)
                ON CONFLICT (secret) DO NOTHING
                "#,
            )
            .bind(secret)
            .bind(keyset_id)
            .bind(*amount as i64)
            .execute(&mut *tx)
            .await?;

            if res.rows_affected() == 0 {
                tx.rollback().await?;
                return Err(SpentSecretError::AlreadySpent(secret.clone()));
            }
        }

        tx.commit().await?;
        Ok(())
    }

    async fn is_spent(&self, secret: &str) -> Result<bool, SpentSecretError> {
        #[derive(sqlx::FromRow)]
        struct Row {
            #[allow(dead_code)]
            secret: String,
        }

        let record =
            sqlx::query_as::<_, Row>(r#"SELECT secret FROM ecash_spent_secrets WHERE secret = $1"#)
                .bind(secret)
                .fetch_optional(&self.pool)
                .await?;

        Ok(record.is_some())
    }

    async fn check_spent(&self, secrets: &[String]) -> Result<Vec<String>, SpentSecretError> {
        if secrets.is_empty() {
            return Ok(vec![]);
        }

        #[derive(sqlx::FromRow)]
        struct Row {
            secret: String,
        }

        let records = sqlx::query_as::<_, Row>(
            r#"
            SELECT secret FROM ecash_spent_secrets
            WHERE secret = ANY($1)
            "#,
        )
        .bind(secrets)
        .fetch_all(&self.pool)
        .await?;

        Ok(records.into_iter().map(|r| r.secret).collect())
    }

    async fn unmark_spent(
        &self,
        secrets: &[(String, String, u64)],
    ) -> Result<(), SpentSecretError> {
        if secrets.is_empty() {
            return Ok(());
        }

        let secret_keys: Vec<String> = secrets.iter().map(|(s, _, _)| s.clone()).collect();
        sqlx::query(
            r#"
            DELETE FROM ecash_spent_secrets
            WHERE secret = ANY($1)
            "#,
        )
        .bind(&secret_keys)
        .execute(&self.pool)
        .await?;

        Ok(())
    }
}

/// In-memory mock repository for unit testing.
pub struct MockSpentSecretRepository {
    spent: Mutex<HashSet<String>>,
}

impl MockSpentSecretRepository {
    pub fn new() -> Self {
        Self {
            spent: Mutex::new(HashSet::new()),
        }
    }
}

impl Default for MockSpentSecretRepository {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl SpentSecretRepository for MockSpentSecretRepository {
    async fn mark_spent(&self, secrets: &[(String, String, u64)]) -> Result<(), SpentSecretError> {
        let mut guard = self.spent.lock().unwrap_or_else(|e| e.into_inner());

        for (secret, _, _) in secrets {
            if guard.contains(secret) {
                return Err(SpentSecretError::AlreadySpent(secret.clone()));
            }
        }

        for (secret, _, _) in secrets {
            guard.insert(secret.clone());
        }

        Ok(())
    }

    async fn is_spent(&self, secret: &str) -> Result<bool, SpentSecretError> {
        let guard = self.spent.lock().unwrap_or_else(|e| e.into_inner());
        Ok(guard.contains(secret))
    }

    async fn check_spent(&self, secrets: &[String]) -> Result<Vec<String>, SpentSecretError> {
        let guard = self.spent.lock().unwrap_or_else(|e| e.into_inner());
        Ok(secrets
            .iter()
            .filter(|s| guard.contains(*s))
            .cloned()
            .collect())
    }

    async fn unmark_spent(
        &self,
        secrets: &[(String, String, u64)],
    ) -> Result<(), SpentSecretError> {
        let mut guard = self.spent.lock().unwrap_or_else(|e| e.into_inner());
        for (secret, _, _) in secrets {
            guard.remove(secret);
        }
        Ok(())
    }
}
