//! Shared application state.
//!
//! `AppState` is constructed once at startup and shared (via `Arc`) with all
//! request handlers. It holds the database pool, resolved configuration, and
//! domain services. New services are added here as the system grows.

use std::sync::Arc;

use crate::config::AppConfig;
use havenpay_identity::IdentityService;
use havenpay_ledger::LedgerService;
use havenpay_payments::PaymentService;
use sqlx::PgPool;

/// Shared, read-only application state available to all handlers.
#[derive(Clone)]
pub struct AppState {
    inner: Arc<AppStateInner>,
}

pub struct AppStateInner {
    pub db: PgPool,
    pub config: AppConfig,
    pub identity: IdentityService,
    pub ledger: Option<LedgerService>,
    pub payments: Option<PaymentService>,
}

impl AppState {
    /// Create a new `AppState`.
    pub fn new(
        db: PgPool,
        config: AppConfig,
        identity: IdentityService,
        ledger: Option<LedgerService>,
        payments: Option<PaymentService>,
    ) -> Self {
        Self {
            inner: Arc::new(AppStateInner {
                db,
                config,
                identity,
                ledger,
                payments,
            }),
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

    /// Returns a reference to the ledger service.
    pub fn ledger(&self) -> &LedgerService {
        self.inner
            .ledger
            .as_ref()
            .expect("ledger service not initialized")
    }

    /// Returns a reference to the payments service.
    pub fn payments(&self) -> &PaymentService {
        self.inner
            .payments
            .as_ref()
            .expect("payments service not initialized")
    }
}
