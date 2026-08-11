// Copyright (c) 2026 HavenPay Technologies Limited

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_page_request_default() {
        let req = PageRequest::default();
        assert_eq!(req.offset, 0);
        assert_eq!(req.limit, 50);
    }

    #[test]
    fn test_common_repository_error_display() {
        assert_eq!(
            format!("{}", CommonRepositoryError::NotFound),
            "record not found"
        );
        assert_eq!(
            format!("{}", CommonRepositoryError::Conflict("email exists".into())),
            "unique constraint violation: email exists"
        );
        assert_eq!(
            format!(
                "{}",
                CommonRepositoryError::Database("connection timeout".into())
            ),
            "database error: connection timeout"
        );
        assert_eq!(
            format!(
                "{}",
                CommonRepositoryError::Serialization("invalid json".into())
            ),
            "serialisation error: invalid json"
        );
        assert_eq!(
            format!(
                "{}",
                CommonRepositoryError::InvalidState("account frozen".into())
            ),
            "invalid domain state: account frozen"
        );
    }

    #[test]
    fn test_from_sqlx_error() {
        let not_found = sqlx::Error::RowNotFound;
        let err: CommonRepositoryError = not_found.into();
        assert!(matches!(err, CommonRepositoryError::NotFound));

        let pool_closed = sqlx::Error::PoolClosed;
        let err_db: CommonRepositoryError = pool_closed.into();
        assert!(matches!(err_db, CommonRepositoryError::Database(_)));
    }
}
