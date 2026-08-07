//! Shared application state.
//!
//! `AppState` is constructed once at startup and shared (via `Arc`) with all
//! request handlers. It holds the database pool, resolved configuration, and
//! build metadata. Domain services will be added here as the system grows.

use crate::config::AppConfig;
use sqlx::PgPool;
use std::sync::Arc;

/// Shared, read-only application state available to all handlers.
#[derive(Debug, Clone)]
pub struct AppState {
    inner: Arc<AppStateInner>,
}

#[derive(Debug)]
struct AppStateInner {
    pub db: PgPool,
    pub config: AppConfig,
}

impl AppState {
    /// Create a new `AppState` wrapping the given pool and configuration.
    pub fn new(db: PgPool, config: AppConfig) -> Self {
        Self {
            inner: Arc::new(AppStateInner { db, config }),
        }
    }

    /// Returns a reference to the database connection pool.
    pub fn db(&self) -> &PgPool {
        &self.inner.db
    }

    /// Returns a reference to the application configuration.
    pub fn config(&self) -> &AppConfig {
        &self.inner.config
    }

    /// Build version string.
    pub fn version(&self) -> &str {
        &self.inner.config.build.version
    }

    /// Build commit SHA.
    pub fn build_sha(&self) -> &str {
        &self.inner.config.build.sha
    }
}
