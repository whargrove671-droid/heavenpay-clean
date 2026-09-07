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
use havenpay_treasury::TreasuryService;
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
    pub treasury: Option<TreasuryService>,
    pub ecash: Option<havenpay_ecash::MintService>,
    pub rate_limiter: Arc<crate::middleware::rate_limit::RateLimiter>,
    pub idempotency: Arc<dyn havenpay_common::idempotency::IdempotencyRepository>,
}

impl AppState {
    /// Create a new `AppState`.
    #[allow(dead_code)]
    pub fn new(
        db: PgPool,
        config: AppConfig,
        identity: IdentityService,
        ledger: Option<LedgerService>,
        payments: Option<PaymentService>,
        treasury: Option<TreasuryService>,
    ) -> Self {
        Self::with_ecash(db, config, identity, ledger, payments, treasury, None)
    }

    /// Create a new `AppState` with optional ecash service.
    pub fn with_ecash(
        db: PgPool,
        config: AppConfig,
        identity: IdentityService,
        ledger: Option<LedgerService>,
        payments: Option<PaymentService>,
        treasury: Option<TreasuryService>,
        ecash: Option<havenpay_ecash::MintService>,
    ) -> Self {
        let rate_limiter = Arc::new(crate::middleware::rate_limit::RateLimiter::new(
            config.rate_limit.max_attempts,
            config.rate_limit.window_secs,
        ));
        let idempotency: Arc<dyn havenpay_common::idempotency::IdempotencyRepository> = Arc::new(
            havenpay_common::idempotency::PgIdempotencyRepository::new(db.clone()),
        );

        Self {
            inner: Arc::new(AppStateInner {
                db,
                config,
                identity,
                ledger,
                payments,
                treasury,
                ecash,
                rate_limiter,
                idempotency,
            }),
        }
    }

    /// Returns a reference to the idempotency repository.
    pub fn idempotency(&self) -> &Arc<dyn havenpay_common::idempotency::IdempotencyRepository> {
        &self.inner.idempotency
    }

    /// Returns a reference to the rate limiter.
    pub fn rate_limiter(&self) -> &crate::middleware::rate_limit::RateLimiter {
        &self.inner.rate_limiter
    }

    /// Returns a reference to the database connection pool.
    pub fn db(&self) -> &PgPool {
        &self.inner.db
    }

    /// Returns a reference to the application configuration.
    #[allow(dead_code)]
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
    #[allow(dead_code)]
    pub fn ledger(&self) -> &LedgerService {
        self.inner
            .ledger
            .as_ref()
            .expect("ledger service not initialized")
    }

    pub fn ledger_service(&self) -> Result<&LedgerService, crate::errors::ApiError> {
        self.inner.ledger.as_ref().ok_or_else(|| {
            crate::errors::ApiError::service_unavailable("ledger service unavailable".to_string())
        })
    }

    /// Returns a reference to the payments service.
    #[allow(dead_code)]
    pub fn payments(&self) -> &PaymentService {
        self.inner
            .payments
            .as_ref()
            .expect("payments service not initialized")
    }

    pub fn payments_service(&self) -> Result<&PaymentService, crate::errors::ApiError> {
        self.inner.payments.as_ref().ok_or_else(|| {
            crate::errors::ApiError::service_unavailable("payments service unavailable".to_string())
        })
    }

    /// Returns a reference to the treasury service.
    #[allow(dead_code)]
    pub fn treasury(&self) -> &TreasuryService {
        self.inner
            .treasury
            .as_ref()
            .expect("treasury service not initialized")
    }

    pub fn treasury_service(&self) -> Result<&TreasuryService, crate::errors::ApiError> {
        self.inner.treasury.as_ref().ok_or_else(|| {
            crate::errors::ApiError::service_unavailable("treasury service unavailable".to_string())
        })
    }

    /// Returns a reference to the ecash mint service.
    pub fn ecash_service(&self) -> Result<&havenpay_ecash::MintService, crate::errors::ApiError> {
        self.inner.ecash.as_ref().ok_or_else(|| {
            crate::errors::ApiError::service_unavailable(
                "ecash mint service unavailable".to_string(),
            )
        })
    }
}
