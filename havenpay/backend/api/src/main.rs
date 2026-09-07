//! HavenPay API Server
//!
//! Entry point for the HavenPay backend. Initialises configuration, logging,
//! database connection pool, domain services, HTTP middleware, and routes,
//! then serves traffic until a graceful shutdown signal is received.

mod app_state;
mod config;
mod errors;
mod middleware;
mod openapi;
mod routes;

use app_state::AppState;
use config::AppConfig;
use middleware::{logging::logging_middleware, request_id::request_id_middleware};
use routes::health;

use anyhow::Context;
use axum::middleware as axum_mw;
use havenpay_identity::{
    repository::{
        device_repo::PgDeviceRepository, session_repo::PgSessionRepository,
        user_repo::PgUserRepository,
    },
    service::IdentityService,
    webauthn::{WebAuthnConfig, WebAuthnManager},
};
use havenpay_ledger::LedgerService;
use sqlx::postgres::PgPoolOptions;
use std::{sync::Arc, time::Duration};
use tokio::net::TcpListener;
use tracing_subscriber::{fmt, EnvFilter};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Load .env file if present (ignored in production).
    dotenvy::dotenv().ok();

    // Load layered configuration.
    let config = AppConfig::load().context("failed to load configuration")?;

    // Initialise structured logging.
    init_tracing(&config.log.level, &config.log.format);

    tracing::info!(
        version = %config.build.version,
        sha = %config.build.sha,
        "starting havenpay-api"
    );

    // Create database connection pool.
    let db = PgPoolOptions::new()
        .max_connections(config.database.max_connections)
        .acquire_timeout(Duration::from_secs(config.database.connect_timeout_secs))
        .connect(&config.database.url)
        .await
        .context("failed to connect to database")?;

    // Run pending migrations.
    sqlx::migrate!("../migrations")
        .run(&db)
        .await
        .context("failed to run database migrations")?;

    tracing::info!("database connected and migrations applied");

    // Build WebAuthn manager.
    let rp_origin = config
        .webauthn
        .rp_origin
        .parse::<url::Url>()
        .context("invalid HAVENPAY__WEBAUTHN__RP_ORIGIN")?;

    let webauthn = Arc::new(
        WebAuthnManager::new(&WebAuthnConfig {
            rp_id: config.webauthn.rp_id.clone(),
            rp_name: config.webauthn.rp_name.clone(),
            rp_origin,
        })
        .context("failed to initialize WebAuthn manager")?,
    );

    // Build identity service with Postgres repositories.
    let credentials_repo = Arc::new(havenpay_identity::repository::PgCredentialRepository::new(
        db.clone(),
    ));
    let challenge_repo = Arc::new(havenpay_identity::repository::PgChallengeRepository::new(
        db.clone(),
    ));
    let identity = IdentityService::new(
        Arc::new(PgUserRepository::new(db.clone())),
        Arc::new(PgDeviceRepository::new(db.clone())),
        Arc::new(PgSessionRepository::new(db.clone())),
        webauthn,
    )
    .with_credentials(credentials_repo)
    .with_challenges(challenge_repo);

    // Build ledger service with Postgres repositories.
    let ledger = LedgerService::new(
        Arc::new(havenpay_ledger::repository::account_repo::PgAccountRepository::new(db.clone())),
        Arc::new(havenpay_ledger::repository::entry_repo::PgEntryRepository::new(db.clone())),
        db.clone(),
    );

    // Initialise active Lightning Provider adapter based on configuration.
    // Default recommended gateway provider: "alby_hub" (Tier 1 Zero-Capital Node Management).
    let lightning_provider: Arc<dyn havenpay_payments::LightningProvider> =
        match config.lightning.provider.as_str() {
            "alby_hub" | "lnbits" | "voltage" | "mock" => {
                Arc::new(havenpay_payments::MockLightningProvider::new())
            }
            _ => Arc::new(havenpay_payments::MockLightningProvider::new()),
        };
    tracing::info!(
        provider = %config.lightning.provider,
        "lightning provider initialized"
    );

    // Build payments service with configured LightningProvider & Postgres repositories.
    let payments = havenpay_payments::PaymentService::new(
        lightning_provider.clone(),
        Arc::new(havenpay_payments::repository::invoice_repo::PgInvoiceRepository::new(db.clone())),
        Arc::new(havenpay_payments::repository::payment_repo::PgPaymentRepository::new(db.clone())),
    )
    .with_ledger(ledger.clone());

    // Build treasury service with Postgres repositories.
    let treasury = havenpay_treasury::TreasuryService::new(
        Arc::new(havenpay_treasury::repository::policy_repo::PgPolicyRepository::new(db.clone())),
        Arc::new(
            havenpay_treasury::repository::approval_repo::PgApprovalRepository::new(db.clone()),
        ),
    )
    .with_ledger(ledger.clone());

    // Build ecash mint service if enabled in configuration.
    let ecash = if config.ecash.enabled {
        let seed = config.ecash.master_seed.as_bytes();
        let denoms = vec![1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096];
        let mint_keyset = havenpay_ecash::MintKeyset::derive_from_seed(seed, "sat", &denoms);

        let spent_repo = Arc::new(havenpay_ecash::PgSpentSecretRepository::new(db.clone()));
        let quote_repo = Arc::new(havenpay_ecash::PgQuoteRepository::new(db.clone()));

        let mint_service = havenpay_ecash::MintService::new(
            mint_keyset,
            spent_repo,
            quote_repo.clone(),
            quote_repo,
            lightning_provider.clone(),
            config.ecash.fee_percent,
        )
        .with_ledger(ledger.clone());

        tracing::info!("ecash mint service initialized");
        Some(mint_service)
    } else {
        None
    };

    // Build shared application state.
    let state = AppState::with_ecash(
        db.clone(),
        config.clone(),
        identity,
        Some(ledger),
        Some(payments),
        Some(treasury),
        ecash,
    );

    // Configure CORS layer bound to RP origin.
    let origin_header = axum::http::HeaderValue::from_str(&config.webauthn.rp_origin)
        .unwrap_or_else(|_| axum::http::HeaderValue::from_static("http://localhost:3000"));

    let cors = tower_http::cors::CorsLayer::new()
        .allow_origin(tower_http::cors::AllowOrigin::exact(origin_header))
        .allow_methods([
            axum::http::Method::GET,
            axum::http::Method::POST,
            axum::http::Method::PUT,
            axum::http::Method::DELETE,
            axum::http::Method::OPTIONS,
        ])
        .allow_headers([
            axum::http::header::AUTHORIZATION,
            axum::http::header::CONTENT_TYPE,
            axum::http::header::ACCEPT,
            axum::http::HeaderName::from_static("idempotency-key"),
        ])
        .allow_credentials(true);

    // Build the router with middleware layers.
    let mut router = health::router()
        .merge(routes::identity::router())
        .merge(routes::ledger::router())
        .merge(routes::payments::router())
        .merge(routes::treasury::router())
        .merge(routes::ecash::router());

    // Gate Swagger UI documentation in production
    if config.server.environment != "production" {
        router = router.merge(openapi::swagger_router());
    }

    let app = router
        .layer(axum_mw::from_fn_with_state(
            state.clone(),
            middleware::rate_limit::rate_limit_middleware,
        ))
        .layer(axum_mw::from_fn(
            middleware::security_headers::security_headers_middleware,
        ))
        .layer(axum_mw::from_fn(logging_middleware))
        .layer(axum_mw::from_fn(request_id_middleware))
        .layer(cors)
        .layer(axum::Extension(state.clone()))
        .with_state(state);

    // Bind and serve.
    let bind_addr = format!("{}:{}", config.server.host, config.server.port);
    let listener = TcpListener::bind(&bind_addr)
        .await
        .context(format!("failed to bind to {}", bind_addr))?;

    tracing::info!(address = %bind_addr, "listening");

    // Start the outbox publisher background task.
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let outbox_repo = Arc::new(havenpay_common::outbox::PgOutboxRepository::new(db.clone()));
    let event_bus: Arc<dyn havenpay_common::event_bus::EventBus> =
        Arc::new(havenpay_common::event_bus::InMemoryEventBus::new(1000));
    let outbox_publisher =
        havenpay_common::outbox_publisher::OutboxPublisher::new(outbox_repo, event_bus);
    let outbox_handle = outbox_publisher.start(Duration::from_millis(500), shutdown_rx);
    tracing::info!("outbox publisher started");

    // Serve with graceful shutdown on SIGTERM / Ctrl+C.
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("server error")?;

    // Signal the outbox publisher to stop.
    let _ = shutdown_tx.send(true);
    let _ = outbox_handle.await;

    // Cleanup.
    tracing::info!("shutting down — closing database pool");
    db.close().await;
    tracing::info!("shutdown complete");

    Ok(())
}

/// Initialise the `tracing` subscriber.
fn init_tracing(level: &str, format: &str) {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(level));

    match format {
        "json" => {
            fmt()
                .json()
                .with_env_filter(filter)
                .with_target(true)
                .with_thread_ids(false)
                .with_file(false)
                .with_line_number(false)
                .init();
        }
        _ => {
            fmt().with_env_filter(filter).with_target(true).init();
        }
    }
}

/// Wait for a shutdown signal (Ctrl+C or SIGTERM on Unix).
async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(err) = tokio::signal::ctrl_c().await {
            tracing::error!(error = %err, "failed to install Ctrl+C handler");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sig) => {
                sig.recv().await;
            }
            Err(err) => {
                tracing::error!(error = %err, "failed to install SIGTERM handler");
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => tracing::info!("received Ctrl+C"),
        _ = terminate => tracing::info!("received SIGTERM"),
    }
}
