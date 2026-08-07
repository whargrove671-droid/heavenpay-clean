//! Shared application state.
//!
//! `AppState` is constructed once at startup and shared (via `Arc`) with all
//! request handlers. It holds the database pool, resolved configuration, and
//! domain services. New services are added here as the system grows.

use std::sync::Arc;

use crate::config::AppConfig;
use havenpay_identity::IdentityService;
use sqlx::PgPool;

/// Shared, read-only application state available to all handlers.
#[derive(Debug, Clone)]
pub struct AppState {
    inner: Arc<AppStateInner>,
}

#[derive(Debug)]
struct AppStateInner {
    pub db: PgPool,
    pub config: AppConfig,
    pub identity: IdentityService,
}

impl AppState {
    /// Create a new `AppState`.
    pub fn new(db: PgPool, config: AppConfig, identity: IdentityService) -> Self {
        Self {
            inner: Arc::new(AppStateInner { db, config, identity }),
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

    /// Returns a reference to the identity service.
    pub fn identity(&self) -> &IdentityService {
        &self.inner.identity
    }
}
