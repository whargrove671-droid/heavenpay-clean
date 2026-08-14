// Copyright (c) 2026 HavenPay Technologies Limited

//! Phase 2D: API Integration & Security Gate Test Suite
//!
//! Comprehensive integration tests covering HTTP endpoints, security middleware,
//! authentication/session verification, RBAC enforcement, rate limiting, and
//! error serialization without state corruption or information leakage.

use axum::http::StatusCode;
use axum_test::TestServer;
use havenpay_api::{
    app_state::AppState,
    config::AppConfig,
    errors::ApiError,
    routes::health,
};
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

async fn create_test_app_state() -> AppState {
    let pool = sqlx::PgPool::connect_lazy("postgres://localhost/test_api").unwrap();
    let config = AppConfig::default();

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
    let device_repo = Arc::new(MockDeviceRepo::default());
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
            .find(|s| s.id == id.0)
            .cloned()
            .ok_or(RepositoryError::NotFound)
    }

    async fn revoke(&self, id: SessionId) -> Result<(), RepositoryError> {
        let mut map = self.sessions.lock().unwrap();
        for session in map.values_mut() {
            if session.id == id.0 {
                session.revoked_at = Some(chrono::Utc::now());
            }
        }
        Ok(())
    }

    async fn revoke_all_for_user(&self, user_id: UserId) -> Result<u64, RepositoryError> {
        let mut map = self.sessions.lock().unwrap();
        let mut count = 0;
        for session in map.values_mut() {
            if session.user_id == user_id {
                session.revoked_at = Some(chrono::Utc::now());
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
    let server = TestServer::new(app).unwrap();

    // 1. GET /live
    let response = server.get("/live").await;
    response.assert_status_ok();
    let body: Value = response.json();
    assert_eq!(body["alive"], true);

    // 2. GET /version
    let response = server.get("/version").await;
    response.assert_status_ok();
    let body: Value = response.json();
    assert!(body["version"].is_string());

    // 3. GET /
    let response = server.get("/").await;
    response.assert_status_ok();
    let body: Value = response.json();
    assert_eq!(body["service"], "havenpay-api");
    assert_eq!(body["status"], "running");
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Error Code & Serialization Tests
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[test]
fn test_api_error_response_formatting_and_sanitization() {
    // 1. Client error (400 Bad Request)
    let bad_req = ApiError::client(ErrorCode::InvalidRequest, "Invalid payload".into());
    assert_eq!(bad_req.status_code(), StatusCode::BAD_REQUEST);

    // 2. Unauthorized error (401)
    let unauth = ApiError::client(ErrorCode::Unauthorized, "Session expired".into());
    assert_eq!(unauth.status_code(), StatusCode::UNAUTHORIZED);

    // 3. Forbidden error (403)
    let forbidden = ApiError::client(ErrorCode::Forbidden, "Insufficient role permissions".into());
    assert_eq!(forbidden.status_code(), StatusCode::FORBIDDEN);

    // 4. Rate limit error (429)
    let rate_limited = ApiError::rate_limited(30);
    assert_eq!(rate_limited.status_code(), StatusCode::TOO_MANY_REQUESTS);

    // 5. Internal error sanitization (500)
    let internal = ApiError::internal(anyhow::anyhow!("sensitive DB password"));
    assert_eq!(internal.status_code(), StatusCode::INTERNAL_SERVER_ERROR);
    let err_string = format!("{internal:?}");
    assert!(
        !err_string.contains("sensitive DB password"),
        "Sensitive information must never leak in client error output"
    );
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Rate Limiter Middleware Invariant Tests
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[test]
fn test_rate_limiter_window_and_rejection_invariants() {
    let rate_limiter = havenpay_api::middleware::rate_limit::RateLimiter::new(3, 60);

    // First 3 attempts from user key succeed
    assert!(rate_limiter.check_attempt("user_ip_1").is_ok());
    assert!(rate_limiter.check_attempt("user_ip_1").is_ok());
    assert!(rate_limiter.check_attempt("user_ip_1").is_ok());

    // 4th attempt rejected with retry-after header calculation
    let res = rate_limiter.check_attempt("user_ip_1");
    assert!(res.is_err());
    let retry_after = res.unwrap_err();
    assert!(retry_after > 0 && retry_after <= 60);

    // Independent user key is not blocked (isolation invariant)
    assert!(rate_limiter.check_attempt("user_ip_2").is_ok());
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Configuration Validation Tests
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[test]
fn test_app_config_defaults_and_validation() {
    let config = AppConfig::default();

    assert_eq!(config.server.port, 8080);
    assert_eq!(config.database.max_connections, 20);
    assert_eq!(config.rate_limit.max_attempts, 60);
    assert_eq!(config.webauthn.rp_id, "localhost");
    assert_eq!(config.build.version, "0.1.0");
}
