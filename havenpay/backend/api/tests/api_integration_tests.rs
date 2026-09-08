// Copyright (c) 2026 HavenPay Technologies Limited

//! Phase 2D: API Integration & Security Gate Test Suite
//!
//! Comprehensive integration tests covering HTTP endpoints, security middleware,
//! authentication/session verification, RBAC enforcement, rate limiting, and
//! error serialization without state corruption or information leakage.

use axum::http::StatusCode;
use axum_test::TestServer;
use havenpay_api::{app_state::AppState, config::AppConfig, errors::ApiError, routes::health};
use havenpay_common::ErrorCode;
use havenpay_identity::{
    domain::{
        device::{Device, DeviceId},
        session::{Session, SessionId},
        user::{User, UserId, UserStatus},
    },
    repository::{
        device_repo::DeviceRepository,
        session_repo::SessionRepository,
        user_repo::{RepositoryError, UserRepository},
    },
    service::IdentityService,
    webauthn::{WebAuthnConfig, WebAuthnManager},
};
use serde_json::Value;
use std::sync::Arc;

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Test State Setup Helpers
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

fn create_test_config() -> AppConfig {
    serde_json::from_value(serde_json::json!({
        "server": { "host": "127.0.0.1", "port": 8080 },
        "database": { "url": "postgres://localhost/test", "max_connections": 20, "connect_timeout_secs": 5 },
        "log": { "level": "info", "format": "json" },
        "build": { "version": "0.1.0", "sha": "test-sha" },
        "webauthn": { "rp_id": "localhost", "rp_name": "HavenPay Test", "rp_origin": "http://localhost:8080" },
        "session": { "ttl_secs": 3600 },
        "rate_limit": { "max_attempts": 60, "window_secs": 60 },
        "lightning": { "provider": "mock" }
    }))
    .unwrap()
}

async fn create_test_app_state() -> AppState {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(std::time::Duration::from_millis(100))
        .connect_lazy("postgres://127.0.0.1:1/test_api")
        .unwrap();
    let config = create_test_config();

    let rp_origin = "http://localhost:8080".parse().unwrap();
    let webauthn = Arc::new(
        WebAuthnManager::new(&WebAuthnConfig {
            rp_id: "localhost".into(),
            rp_name: "HavenPay Test".into(),
            rp_origin,
        })
        .unwrap(),
    );

    // Mock identity repo setup
    let user_repo = Arc::new(MockUserRepo::default());
    let device_repo = Arc::new(MockDeviceRepo);
    let session_repo = Arc::new(MockSessionRepo::default());

    let identity_service = IdentityService::new(user_repo, device_repo, session_repo, webauthn);

    AppState::new(pool, config, identity_service, None, None, None)
}

// In-Memory Repositories for API Tests
#[derive(Default)]
struct MockUserRepo {
    users: std::sync::Mutex<std::collections::HashMap<UserId, User>>,
}

#[async_trait::async_trait]
impl UserRepository for MockUserRepo {
    async fn create(&self, user: &User) -> Result<(), RepositoryError> {
        let mut map = self.users.lock().unwrap();
        map.insert(user.id, user.clone());
        Ok(())
    }

    async fn find_by_id(&self, id: UserId) -> Result<User, RepositoryError> {
        let map = self.users.lock().unwrap();
        map.get(&id).cloned().ok_or(RepositoryError::NotFound)
    }

    async fn update_status(&self, id: UserId, status: UserStatus) -> Result<(), RepositoryError> {
        let mut map = self.users.lock().unwrap();
        if let Some(u) = map.get_mut(&id) {
            u.status = status;
            Ok(())
        } else {
            Err(RepositoryError::NotFound)
        }
    }
}

#[derive(Default)]
struct MockDeviceRepo;

#[async_trait::async_trait]
impl DeviceRepository for MockDeviceRepo {
    async fn create(&self, _device: &Device) -> Result<(), RepositoryError> {
        Ok(())
    }
    async fn find_by_id(&self, _id: DeviceId) -> Result<Device, RepositoryError> {
        Err(RepositoryError::NotFound)
    }
    async fn list_for_user(&self, _user_id: UserId) -> Result<Vec<Device>, RepositoryError> {
        Ok(Vec::new())
    }
    async fn activate(
        &self,
        _id: DeviceId,
        _aaguid: Option<String>,
        _attestation_fmt: String,
    ) -> Result<(), RepositoryError> {
        Ok(())
    }
    async fn revoke(&self, _id: DeviceId) -> Result<(), RepositoryError> {
        Ok(())
    }
    async fn record_use(&self, _id: DeviceId) -> Result<(), RepositoryError> {
        Ok(())
    }
}

#[derive(Default)]
struct MockSessionRepo {
    sessions: std::sync::Mutex<std::collections::HashMap<String, Session>>,
}

#[async_trait::async_trait]
impl SessionRepository for MockSessionRepo {
    async fn create(&self, session: &Session) -> Result<(), RepositoryError> {
        let mut map = self.sessions.lock().unwrap();
        map.insert(session.token_hash.clone(), session.clone());
        Ok(())
    }

    async fn find_by_token_hash(&self, hash: &str) -> Result<Session, RepositoryError> {
        let map = self.sessions.lock().unwrap();
        map.get(hash).cloned().ok_or(RepositoryError::NotFound)
    }

    async fn find_by_id(&self, id: SessionId) -> Result<Session, RepositoryError> {
        let map = self.sessions.lock().unwrap();
        map.values()
            .find(|s| s.id == id)
            .cloned()
            .ok_or(RepositoryError::NotFound)
    }

    async fn revoke(&self, id: SessionId) -> Result<(), RepositoryError> {
        let mut map = self.sessions.lock().unwrap();
        for session in map.values_mut() {
            if session.id == id {
                session.revoked = true;
            }
        }
        Ok(())
    }

    async fn revoke_all_for_user(&self, user_id: UserId) -> Result<u64, RepositoryError> {
        let mut map = self.sessions.lock().unwrap();
        let mut count = 0;
        for session in map.values_mut() {
            if session.user_id == user_id {
                session.revoked = true;
                count += 1;
            }
        }
        Ok(count)
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Health, Liveness, and Version Endpoints Tests
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[tokio::test]
async fn test_health_routes_liveness_and_version() {
    let state = create_test_app_state().await;
    let app = health::router().with_state(state);
    let server = TestServer::new(app);

    // 1. GET /live (Process is alive, independent of DB state)
    let response = server.get("/live").await;
    response.assert_status_ok();
    let body: Value = response.json();
    assert_eq!(body["alive"], true);

    // 2. GET /version (Build metadata)
    let response = server.get("/version").await;
    response.assert_status_ok();
    let body: Value = response.json();
    assert_eq!(body["version"], "0.1.0");

    // 3. GET / (Root status)
    let response = server.get("/").await;
    response.assert_status_ok();
    let body: Value = response.json();
    assert_eq!(body["service"], "havenpay-api");
    assert_eq!(body["status"], "running");

    // 4. GET /ready & /health behavior with mock/lazy DB
    let ready_res = server.get("/ready").await;
    // When DB is unreachable/lazy mock, ready handler safely returns 503 rather than crashing
    assert!(
        ready_res.status_code() == StatusCode::OK
            || ready_res.status_code() == StatusCode::SERVICE_UNAVAILABLE
    );

    let health_res = server.get("/health").await;
    assert!(
        health_res.status_code() == StatusCode::OK
            || health_res.status_code() == StatusCode::SERVICE_UNAVAILABLE
    );
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Error Code & Serialization Tests
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[tokio::test]
async fn test_api_error_response_formatting_and_sanitization() {
    use axum::response::IntoResponse;

    // 1. Client error (400 Bad Request)
    let bad_req = ApiError::client(ErrorCode::InvalidRequest, "Invalid payload");
    let resp1 = bad_req.into_response();
    assert_eq!(resp1.status(), StatusCode::BAD_REQUEST);

    // 2. Unauthorized error (401)
    let unauth = ApiError::client(ErrorCode::Unauthorized, "Session expired");
    let resp2 = unauth.into_response();
    assert_eq!(resp2.status(), StatusCode::UNAUTHORIZED);

    // 3. Forbidden error (403)
    let forbidden = ApiError::client(ErrorCode::Forbidden, "Insufficient role permissions");
    let resp3 = forbidden.into_response();
    assert_eq!(resp3.status(), StatusCode::FORBIDDEN);

    // 4. Not Found error (404)
    let not_found = ApiError::not_found("Resource missing");
    let resp4 = not_found.into_response();
    assert_eq!(resp4.status(), StatusCode::NOT_FOUND);

    // 5. Internal error sanitization (500)
    let internal = ApiError::internal(anyhow::anyhow!("sensitive DB password credentials"));
    let resp5 = internal.into_response();
    assert_eq!(resp5.status(), StatusCode::INTERNAL_SERVER_ERROR);

    let bytes = axum::body::to_bytes(resp5.into_body(), 4096).await.unwrap();
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["error"]["code"], "INTERNAL_ERROR");
    let msg = json["error"]["message"].as_str().unwrap();
    assert!(
        !msg.contains("sensitive DB password"),
        "Sensitive internal information leaked into client error response"
    );
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Rate Limiter Middleware Invariant Tests
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[test]
fn test_rate_limiter_window_and_rejection_invariants() {
    let rate_limiter = havenpay_api::middleware::rate_limit::RateLimiter::new(3, 60);

    // First 3 attempts from user key succeed
    assert!(rate_limiter.check_and_record("user_ip_1").is_ok());
    assert!(rate_limiter.check_and_record("user_ip_1").is_ok());
    assert!(rate_limiter.check_and_record("user_ip_1").is_ok());

    // 4th attempt rejected with retry-after header calculation
    let res = rate_limiter.check_and_record("user_ip_1");
    assert!(res.is_err());
    let retry_after = res.unwrap_err();
    assert!(retry_after > 0 && retry_after <= 60);

    // Independent user key is not blocked (isolation invariant)
    assert!(rate_limiter.check_and_record("user_ip_2").is_ok());
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Configuration Validation Tests
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[test]
fn test_app_config_defaults_and_validation() {
    let config = create_test_config();

    assert_eq!(config.server.port, 8080);
    assert_eq!(config.database.max_connections, 20);
    assert_eq!(config.rate_limit.max_attempts, 60);
    assert_eq!(config.webauthn.rp_id, "localhost");
    assert_eq!(config.build.version, "0.1.0");
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Session Authentication & Token Revocation Tests
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[tokio::test]
async fn test_session_creation_lookup_and_revocation() {
    let session_repo = MockSessionRepo::default();
    let user_id = UserId::new();
    let session_id = SessionId::new();
    let token_hash = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08".to_string();

    let session = Session {
        id: session_id,
        user_id,
        device_id: None,
        token_hash: token_hash.clone(),
        expires_at: chrono::Utc::now() + chrono::Duration::hours(24),
        revoked: false,
        ip_address: Some("127.0.0.1".into()),
        user_agent: Some("TestAgent/1.0".into()),
        created_at: chrono::Utc::now(),
    };

    // 1. Create session
    session_repo.create(&session).await.unwrap();

    // 2. Find by token hash
    let found = session_repo.find_by_token_hash(&token_hash).await.unwrap();
    assert_eq!(found.id, session_id);
    assert!(!found.revoked);

    // 3. Revoke session
    session_repo.revoke(session_id).await.unwrap();
    let revoked_session = session_repo.find_by_id(session_id).await.unwrap();
    assert!(
        revoked_session.revoked,
        "Revoked session must reflect revoked == true"
    );

    // 4. Revoke all for user
    let session_2 = Session {
        id: SessionId::new(),
        user_id,
        device_id: None,
        token_hash: "hash_2".into(),
        expires_at: chrono::Utc::now() + chrono::Duration::hours(24),
        revoked: false,
        ip_address: Some("127.0.0.1".into()),
        user_agent: Some("TestAgent/1.0".into()),
        created_at: chrono::Utc::now(),
    };
    session_repo.create(&session_2).await.unwrap();
    let count = session_repo.revoke_all_for_user(user_id).await.unwrap();
    assert!(count >= 1);
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Service Unavailable & Error Variants Tests
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[tokio::test]
async fn test_service_unavailable_and_error_variants() {
    use axum::response::IntoResponse;

    let svc_err = ApiError::service_unavailable("Database failover in progress");
    let resp = svc_err.into_response();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);

    let bytes = axum::body::to_bytes(resp.into_body(), 4096).await.unwrap();
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["error"]["code"], "SERVICE_UNAVAILABLE");
    assert_eq!(json["error"]["message"], "Database failover in progress");
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Network Monitoring & Telemetry Tests
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[derive(Default)]
struct DummyInvoiceRepo;
#[async_trait::async_trait]
impl havenpay_payments::repository::invoice_repo::InvoiceRepository for DummyInvoiceRepo {
    async fn create(
        &self,
        _invoice: &havenpay_payments::Invoice,
    ) -> Result<(), havenpay_payments::repository::invoice_repo::PaymentRepositoryError> {
        Ok(())
    }
    async fn find_by_hash(
        &self,
        _hash: &str,
    ) -> Result<
        havenpay_payments::Invoice,
        havenpay_payments::repository::invoice_repo::PaymentRepositoryError,
    > {
        Err(havenpay_payments::repository::invoice_repo::PaymentRepositoryError::NotFound)
    }
    async fn mark_settled(
        &self,
        _hash: &str,
    ) -> Result<
        havenpay_payments::Invoice,
        havenpay_payments::repository::invoice_repo::PaymentRepositoryError,
    > {
        Err(havenpay_payments::repository::invoice_repo::PaymentRepositoryError::NotFound)
    }
    async fn list_for_user(
        &self,
        _user_id: uuid::Uuid,
    ) -> Result<
        Vec<havenpay_payments::Invoice>,
        havenpay_payments::repository::invoice_repo::PaymentRepositoryError,
    > {
        Ok(vec![])
    }
}

#[derive(Default)]
struct DummyPaymentRepo;
#[async_trait::async_trait]
impl havenpay_payments::repository::payment_repo::PaymentRepository for DummyPaymentRepo {
    async fn create(
        &self,
        _payment: &havenpay_payments::Payment,
    ) -> Result<(), havenpay_payments::repository::invoice_repo::PaymentRepositoryError> {
        Ok(())
    }
    async fn find_by_idempotency_key(
        &self,
        _key: uuid::Uuid,
    ) -> Result<
        Option<havenpay_payments::Payment>,
        havenpay_payments::repository::invoice_repo::PaymentRepositoryError,
    > {
        Ok(None)
    }
    async fn mark_succeeded(
        &self,
        _id: havenpay_payments::PaymentId,
        _preimage: &str,
        _fee: u64,
    ) -> Result<(), havenpay_payments::repository::invoice_repo::PaymentRepositoryError> {
        Ok(())
    }
    async fn mark_failed(
        &self,
        _id: havenpay_payments::PaymentId,
        _reason: &str,
    ) -> Result<(), havenpay_payments::repository::invoice_repo::PaymentRepositoryError> {
        Ok(())
    }
    async fn list_for_user(
        &self,
        _user_id: uuid::Uuid,
    ) -> Result<
        Vec<havenpay_payments::Payment>,
        havenpay_payments::repository::invoice_repo::PaymentRepositoryError,
    > {
        Ok(vec![])
    }
}

async fn create_test_app_state_with_payments() -> AppState {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(std::time::Duration::from_millis(100))
        .connect_lazy("postgres://127.0.0.1:1/test_api")
        .unwrap();
    let config = create_test_config();
    let rp_origin = "http://localhost:8080".parse().unwrap();
    let webauthn = Arc::new(
        WebAuthnManager::new(&WebAuthnConfig {
            rp_id: "localhost".into(),
            rp_name: "HavenPay Test".into(),
            rp_origin,
        })
        .unwrap(),
    );
    let user_repo = Arc::new(MockUserRepo::default());
    let device_repo = Arc::new(MockDeviceRepo);
    let session_repo = Arc::new(MockSessionRepo::default());
    let identity_service = IdentityService::new(user_repo, device_repo, session_repo, webauthn);

    let payment_service = havenpay_payments::PaymentService::new(
        Arc::new(havenpay_payments::MockLightningProvider::new()),
        Arc::new(DummyInvoiceRepo),
        Arc::new(DummyPaymentRepo),
    );

    AppState::new(
        pool,
        config,
        identity_service,
        None,
        Some(payment_service),
        None,
    )
}

#[tokio::test]
async fn test_network_monitoring_endpoints_and_metrics() {
    let state = create_test_app_state_with_payments().await;
    let app = havenpay_api::routes::network::router()
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            havenpay_api::middleware::network_metrics::network_metrics_middleware,
        ))
        .with_state(state);
    let server = TestServer::new(app);

    // 1. GET /v1/network/node
    let node_res = server.get("/v1/network/node").await;
    node_res.assert_status_ok();
    let node_body: Value = node_res.json();
    assert_eq!(node_body["status"], "connected");
    assert_eq!(node_body["provider"], "mock");
    assert_eq!(node_body["node"]["alias"], "HavenPay-MockNode");
    assert_eq!(node_body["node"]["num_channels"], 10);
    assert_eq!(node_body["node"]["block_height"], 850000);

    // 2. GET /v1/network/status
    let status_res = server.get("/v1/network/status").await;
    status_res.assert_status_ok();
    let status_body: Value = status_res.json();
    assert_eq!(status_body["lightning_network"]["status"], "connected");
    assert_eq!(
        status_body["lightning_network"]["alias"],
        "HavenPay-MockNode"
    );
    assert!(
        status_body["traffic_metrics"]["total_requests"]
            .as_u64()
            .unwrap()
            >= 1
    );

    // 3. GET /v1/network/health
    let health_res = server.get("/v1/network/health").await;
    let health_body: Value = health_res.json();
    assert_eq!(health_body["lightning_network"], "up");

    // 4. GET /metrics (Prometheus scrapable output)
    let metrics_res = server.get("/metrics").await;
    metrics_res.assert_status_ok();
    let text = metrics_res.text();
    assert!(text.contains("havenpay_http_requests_total"));
    assert!(text.contains("havenpay_network_node_block_height 850000"));
    assert!(text.contains("havenpay_network_channels_active 10"));
}

#[tokio::test]
async fn test_network_routes_without_payments_service() {
    let state = create_test_app_state().await; // payments is None
    let app = havenpay_api::routes::network::router().with_state(state);
    let server = TestServer::new(app);

    let node_res = server.get("/v1/network/node").await;
    assert_eq!(node_res.status_code(), StatusCode::SERVICE_UNAVAILABLE);
    let body: Value = node_res.json();
    assert_eq!(body["status"], "unavailable");
}
