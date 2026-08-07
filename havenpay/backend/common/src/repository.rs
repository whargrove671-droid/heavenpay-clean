//! Standardised Repository interface traits and error taxonomy.
//!
//! Provides domain-agnostic error handling for database and storage abstractions.

use serde::{Deserialize, Serialize};

/// Standard error taxonomy for repository operations across all domain crates.
#[derive(Debug, thiserror::Error)]
pub enum CommonRepositoryError {
    #[error("record not found")]
    NotFound,

    #[error("unique constraint violation: {0}")]
    Conflict(String),

    #[error("database error: {0}")]
    Database(String),

    #[error("serialisation error: {0}")]
    Serialization(String),

    #[error("invalid domain state: {0}")]
    InvalidState(String),
}

impl From<sqlx::Error> for CommonRepositoryError {
    fn from(err: sqlx::Error) -> Self {
        match err {
            sqlx::Error::RowNotFound => Self::NotFound,
            sqlx::Error::Database(db_err) if db_err.is_unique_violation() => {
                Self::Conflict(db_err.message().to_string())
            }
            other => Self::Database(other.to_string()),
        }
    }
}

/// Standard page parameters for paginated repository queries.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PageRequest {
    pub offset: u64,
    pub limit: u32,
}

impl Default for PageRequest {
    fn default() -> Self {
        Self {
            offset: 0,
            limit: 50,
        }
    }
}
