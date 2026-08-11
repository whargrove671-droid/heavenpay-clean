// Copyright (c) 2026 HavenPay Technologies Limited

//! Recovery code generation, hashing, and verification.

use rand::TryRng;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{domain::user::UserId, repository::user_repo::RepositoryError};

/// Struct representing a user's generated recovery codes.
#[derive(Debug, Clone)]
pub struct GeneratedRecoveryCodes {
    pub raw_codes: Vec<String>,
}

/// Generate 8 unique recovery codes with 128-bit entropy each.
/// Format: `XXXXXXXX-XXXXXXXX-XXXXXXXX-XXXXXXXX` (32 hex chars, 4 groups of 8).
pub fn generate_recovery_codes() -> GeneratedRecoveryCodes {
    let mut raw_codes = Vec::with_capacity(8);
    for _ in 0..8 {
        let mut bytes = [0u8; 16]; // 128-bit entropy
        rand::rng()
            .try_fill_bytes(&mut bytes)
            .unwrap_or_else(|error| match error {});
        let hex_str = hex::encode(bytes).to_uppercase();
        let formatted = format!(
            "{}-{}-{}-{}",
            &hex_str[0..8],
            &hex_str[8..16],
            &hex_str[16..24],
            &hex_str[24..32]
        );
        raw_codes.push(formatted);
    }
    GeneratedRecoveryCodes { raw_codes }
}

/// Compute SHA-256 hash of a recovery code.
pub fn hash_recovery_code(code: &str) -> String {
    let normalized = code.trim().replace('-', "").to_uppercase();
    let mut hasher = Sha256::new();
    hasher.update(normalized.as_bytes());
    hex::encode(hasher.finalize())
}

/// Postgres repository for recovery codes.
pub struct PgRecoveryRepository {
    pool: PgPool,
}

impl PgRecoveryRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Save recovery code hashes for a user.
    pub async fn save_codes(
        &self,
        user_id: UserId,
        codes: &[String],
    ) -> Result<(), RepositoryError> {
        for code in codes {
            let hash = hash_recovery_code(code);
            sqlx::query!(
                r#"
                INSERT INTO recovery_codes (id, user_id, code_hash, created_at)
                VALUES ($1, $2, $3, now())
                ON CONFLICT (code_hash) DO NOTHING
                "#,
                Uuid::new_v4(),
                user_id.0,
                hash,
            )
            .execute(&self.pool)
            .await
            .map_err(RepositoryError::Database)?;
        }
        Ok(())
    }

    /// Verify and consume a recovery code. Returns `Ok(true)` if valid and marked as used,
    /// `Ok(false)` if invalid or already used.
    pub async fn consume_code(
        &self,
        user_id: UserId,
        code: &str,
    ) -> Result<bool, RepositoryError> {
        let hash = hash_recovery_code(code);

        let rows_affected = sqlx::query!(
            r#"
            UPDATE recovery_codes
            SET used_at = now()
            WHERE user_id = $1 AND code_hash = $2 AND used_at IS NULL
            "#,
            user_id.0,
            hash,
        )
        .execute(&self.pool)
        .await
        .map_err(RepositoryError::Database)?
        .rows_affected();

        Ok(rows_affected > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_codes_generation_format() {
        let codes = generate_recovery_codes();
        assert_eq!(codes.raw_codes.len(), 8);
        for code in codes.raw_codes {
            assert_eq!(code.len(), 19); // 16 hex + 3 hyphens
            assert_eq!(code.chars().filter(|c| *c == '-').count(), 3);
        }
    }

    #[test]
    fn recovery_code_hashing_is_case_insensitive_and_ignores_hyphens() {
        let code1 = "A1B2-C3D4-E5F6-7890";
        let code2 = "a1b2c3d4e5f67890";
        assert_eq!(hash_recovery_code(code1), hash_recovery_code(code2));
    }
}