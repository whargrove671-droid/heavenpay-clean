// Copyright (c) 2026 HavenPay Technologies Limited

//! Identity service — orchestrates domain rules, repositories, and WebAuthn ceremonies.
//!
//! This is the primary entry point for the identity domain. HTTP handlers
//! interact only with this service; they do not call repositories directly.
//!
//! ## Thread safety
//!
//! `IdentityService` is `Clone + Send + Sync` and is held in `Arc<AppState>`,
//! shared across all request-handling tasks.

use std::sync::Arc;

use chrono::{Duration, Utc};
use sha2::{Digest, Sha256};
use uuid::Uuid;
use webauthn_rs::prelude::Passkey;

use crate::{
    domain::{
        device::Device,
        session::Session,
        user::{User, UserId},
    },
    repository::{
        credential_repo::CredentialRepository,
        device_repo::DeviceRepository,
        session_repo::SessionRepository,
        user_repo::{RepositoryError, UserRepository},
    },
    webauthn::{WebAuthnError, WebAuthnManager},
};

/// Default session TTL: 24 hours.
const SESSION_TTL_HOURS: i64 = 24;

/// Errors surfaced by the identity service.
#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    #[error("not found")]
    NotFound,
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("user is not active")]
    UserNotActive,
    #[error("session is invalid or expired")]
    InvalidSession,
    #[error("webauthn error: {0}")]
    WebAuthn(#[from] WebAuthnError),
    #[error("internal error: {0}")]
    Internal(#[from] anyhow::Error),
}

impl From<RepositoryError> for IdentityError {
    fn from(e: RepositoryError) -> Self {
        match e {
            RepositoryError::NotFound => Self::NotFound,
            RepositoryError::Conflict(msg) => Self::Conflict(msg),
            RepositoryError::Database(e) => Self::Internal(e.into()),
        }
    }
}

/// The identity service — the application boundary for all identity operations.
#[derive(Clone)]
pub struct IdentityService {
    users: Arc<dyn UserRepository>,
    devices: Arc<dyn DeviceRepository>,
    sessions: Arc<dyn SessionRepository>,
    credentials: Option<Arc<dyn CredentialRepository>>,
    challenges: Option<Arc<dyn crate::repository::ChallengeRepository>>,
    webauthn: Arc<WebAuthnManager>,
    audit: Option<Arc<dyn crate::audit::AuditRepository>>,
}

impl IdentityService {
    pub fn new(
        users: Arc<dyn UserRepository>,
        devices: Arc<dyn DeviceRepository>,
        sessions: Arc<dyn SessionRepository>,
        webauthn: Arc<WebAuthnManager>,
    ) -> Self {
        Self {
            users,
            devices,
            sessions,
            credentials: None,
            challenges: None,
            webauthn,
            audit: None,
        }
    }

    pub fn with_credentials(mut self, credentials: Arc<dyn CredentialRepository>) -> Self {
        self.credentials = Some(credentials);
        self
    }

    pub fn credentials(&self) -> Option<&Arc<dyn CredentialRepository>> {
        self.credentials.as_ref()
    }

    pub fn with_challenges(
        mut self,
        challenges: Arc<dyn crate::repository::ChallengeRepository>,
    ) -> Self {
        self.challenges = Some(challenges);
        self
    }

    pub fn challenges(&self) -> Option<&Arc<dyn crate::repository::ChallengeRepository>> {
        self.challenges.as_ref()
    }

    pub fn with_audit(mut self, audit: Arc<dyn crate::audit::AuditRepository>) -> Self {
        self.audit = Some(audit);
        self
    }

    async fn record_audit(
        &self,
        actor_id: Option<UserId>,
        event: crate::audit::AuditEventKind,
        resource: Option<String>,
        details: Option<serde_json::Value>,
        ip_address: Option<String>,
    ) {
        if let Some(audit) = &self.audit {
            let record =
                crate::audit::AuditRecord::new(actor_id, event, resource, details, ip_address);
            if let Err(e) = audit.record(&record).await {
                tracing::error!(error = %e, "failed to record audit log");
            }
        }
    }

    // -------------------------------------------------------------------------
    // Registration ceremony
    // -------------------------------------------------------------------------

    /// **Step 1**: Create a pending user and begin the WebAuthn registration ceremony.
    ///
    /// Returns the new `UserId`, a `DeviceId` stub, and the JSON options to
    /// send to the authenticator, plus the server-side challenge state that
    /// the caller must persist until step 2.
    pub async fn begin_registration(
        &self,
        display_name: Option<String>,
        device_name: String,
    ) -> Result<BeginRegistrationResult, IdentityError> {
        // Create and persist the user in Pending state.
        let user = User::new(display_name.clone());
        self.users.create(&user).await?;

        // Create a device stub to bind the credential to.
        let device = Device::new(user.id, device_name);
        self.devices.create(&device).await?;

        let dn = display_name.as_deref().unwrap_or("HavenPay User");

        // Start the WebAuthn ceremony; get challenge options + state.
        let (options_json, state_json) = self.webauthn.begin_registration(user.id, dn)?;

        if let Some(challenges) = &self.challenges {
            challenges
                .save(Some(user.id.0), "registration", &state_json, 300)
                .await?;
        }

        tracing::info!(user_id = %user.id, device_id = %device.id, "registration ceremony started");

        Ok(BeginRegistrationResult {
            user_id: user.id,
            device_id: device.id,
            options_json,
            state_json,
        })
    }

    /// **Step 2**: Verify the authenticator response and complete registration.
    ///
    /// On success, the user transitions to `Active`, the device is activated,
    /// and a new session is created.
    ///
    /// `state_json` must be the value returned from `begin_registration`.
    /// `response_json` is the JSON body sent by the client authenticator.
    pub async fn finish_registration(
        &self,
        user_id: UserId,
        device_id: crate::domain::device::DeviceId,
        state_json: &str,
        response_json: &str,
        client_ip: Option<String>,
        user_agent: Option<String>,
    ) -> Result<FinishRegistrationResult, IdentityError> {
        // SEC-02: Reject re-registration on active accounts or existing credentials
        let user = self.users.find_by_id(user_id).await?;
        if user.status != crate::domain::user::UserStatus::Pending {
            return Err(IdentityError::Conflict(
                "user is already active; re-registration is disallowed".to_string(),
            ));
        }

        if let Some(creds) = &self.credentials {
            let existing = creds.find_by_user_id(user_id).await.unwrap_or_default();
            if !existing.is_empty() {
                return Err(IdentityError::Conflict(
                    "credentials already registered for this user".to_string(),
                ));
            }
        }

        let resolved_state = if let Some(challenges) = &self.challenges {
            challenges
                .consume_latest_by_user(user_id.0, "registration")
                .await
                .map_err(|e| match e {
                    crate::repository::user_repo::RepositoryError::NotFound => {
                        IdentityError::Conflict(
                            "registration challenge expired or invalid".to_string(),
                        )
                    }
                    other => IdentityError::Internal(other.into()),
                })?
        } else {
            state_json.to_string()
        };

        // Verify the attestation and get the stored passkey.
        let passkey_json = self
            .webauthn
            .finish_registration(&resolved_state, response_json)?;

        let passkey: Passkey = serde_json::from_str(&passkey_json)
            .map_err(|e| WebAuthnError::Serialisation(e.to_string()))?;

        tracing::info!(user_id = %user_id, "credential verified; storing passkey");

        if let Some(creds) = &self.credentials {
            let stored_cred = crate::webauthn::StoredCredential {
                id: Uuid::new_v4(),
                user_id,
                credential_id: hex::encode(passkey.cred_id().as_ref()),
                passkey_json: passkey_json.clone(),
                created_at: Utc::now(),
                last_used_at: None,
            };
            creds.save(&stored_cred).await?;
        }

        // Activate the device.
        self.devices
            .activate(device_id, None, "none".to_string())
            .await?;

        // Activate the user.
        self.users
            .update_status(user_id, crate::domain::user::UserStatus::Active)
            .await?;

        // Create a session.
        let (raw_token, token_hash) = generate_token();
        let session = Session::new(
            user_id,
            Some(device_id),
            token_hash,
            Utc::now() + Duration::hours(SESSION_TTL_HOURS),
            client_ip,
            user_agent,
        );
        self.sessions.create(&session).await?;

        tracing::info!(user_id = %user_id, session_id = %session.id, "registration complete; session created");

        Ok(FinishRegistrationResult {
            session_id: session.id,
            bearer_token: raw_token,
            expires_at: session.expires_at,
        })
    }

    // -------------------------------------------------------------------------
    // Authentication ceremony
    // -------------------------------------------------------------------------

    /// **Step 1**: Load the user's credentials and begin the WebAuthn authentication ceremony.
    ///
    /// Returns the challenge options JSON and server-side state JSON.
    ///
    /// NOTE: In a production WebAuthn flow the user must first be identified by
    /// a discoverable credential (resident key). This implementation assumes the
    /// user ID is supplied by the client (e.g. from a stored cookie or username
    /// lookup). A full discoverable-credential flow is a follow-up task.
    pub async fn begin_authentication(
        &self,
        user_id: UserId,
        passkeys: Vec<Passkey>,
    ) -> Result<BeginAuthenticationResult, IdentityError> {
        let user = self.users.find_by_id(user_id).await?;
        if !user.can_authenticate() {
            return Err(IdentityError::UserNotActive);
        }

        let (options_json, state_json) = self.webauthn.begin_authentication(passkeys)?;

        if let Some(challenges) = &self.challenges {
            challenges
                .save(Some(user_id.0), "authentication", &state_json, 300)
                .await?;
        }

        Ok(BeginAuthenticationResult {
            options_json,
            state_json,
        })
    }

    /// **Step 2**: Verify the assertion and create a new session.
    #[allow(clippy::too_many_arguments)]
    pub async fn finish_authentication(
        &self,
        user_id: UserId,
        device_id: crate::domain::device::DeviceId,
        state_json: &str,
        response_json: &str,
        stored_passkey: Passkey,
        client_ip: Option<String>,
        user_agent: Option<String>,
    ) -> Result<FinishAuthenticationResult, IdentityError> {
        let resolved_state = if let Some(challenges) = &self.challenges {
            challenges
                .consume_latest_by_user(user_id.0, "authentication")
                .await
                .map_err(|e| match e {
                    crate::repository::user_repo::RepositoryError::NotFound => {
                        IdentityError::Conflict(
                            "authentication challenge expired or invalid".to_string(),
                        )
                    }
                    other => IdentityError::Internal(other.into()),
                })?
        } else {
            state_json.to_string()
        };

        // Verify the assertion and get the updated passkey (incremented sign count).
        let updated_passkey_json = self.webauthn.finish_authentication(
            &resolved_state,
            response_json,
            stored_passkey.clone(),
        )?;

        if let Some(creds) = &self.credentials {
            let cred_id = hex::encode(stored_passkey.cred_id().as_ref());
            creds
                .update_passkey(&cred_id, &updated_passkey_json)
                .await?;
        }

        tracing::info!(user_id = %user_id, "passkey sign count updated cleanly");

        // Record device use.
        self.devices.record_use(device_id).await?;

        // Create a new session.
        let (raw_token, token_hash) = generate_token();
        let session = Session::new(
            user_id,
            Some(device_id),
            token_hash,
            Utc::now() + Duration::hours(SESSION_TTL_HOURS),
            client_ip,
            user_agent,
        );
        self.sessions.create(&session).await?;

        tracing::info!(user_id = %user_id, session_id = %session.id, "authentication complete; session created");

        Ok(FinishAuthenticationResult {
            session_id: session.id,
            bearer_token: raw_token,
            expires_at: session.expires_at,
        })
    }

    // -------------------------------------------------------------------------
    // Session management
    // -------------------------------------------------------------------------

    /// Validate a bearer token and return the associated session and user.
    pub async fn validate_session(
        &self,
        raw_token: &str,
    ) -> Result<(Session, crate::domain::user::User), IdentityError> {
        let token_hash = hash_token(raw_token);
        let session = self.sessions.find_by_token_hash(&token_hash).await?;

        if !session.is_valid() {
            return Err(IdentityError::InvalidSession);
        }

        let user = self.users.find_by_id(session.user_id).await?;
        if !user.can_authenticate() {
            return Err(IdentityError::UserNotActive);
        }

        Ok((session, user))
    }

    /// Revoke a specific session (logout).
    pub async fn revoke_session(
        &self,
        session_id: crate::domain::session::SessionId,
    ) -> Result<(), IdentityError> {
        self.sessions.revoke(session_id).await?;
        tracing::info!(session_id = %session_id, "session revoked");
        Ok(())
    }

    /// Get a user by ID.
    pub async fn get_user(
        &self,
        user_id: UserId,
    ) -> Result<crate::domain::user::User, IdentityError> {
        Ok(self.users.find_by_id(user_id).await?)
    }

    /// List all devices registered to a user.
    pub async fn list_devices(
        &self,
        user_id: UserId,
    ) -> Result<Vec<crate::domain::device::Device>, IdentityError> {
        Ok(self.devices.list_for_user(user_id).await?)
    }

    /// Revoke a device belonging to a user.
    pub async fn revoke_device(
        &self,
        user_id: UserId,
        device_id: crate::domain::device::DeviceId,
    ) -> Result<(), IdentityError> {
        let device = self.devices.find_by_id(device_id).await?;
        if device.user_id != user_id {
            return Err(IdentityError::NotFound);
        }
        self.devices.revoke(device_id).await?;
        self.record_audit(
            Some(user_id),
            crate::audit::AuditEventKind::DeviceRevoked,
            Some(format!("device:{}", device_id)),
            None,
            None,
        )
        .await;
        tracing::info!(user_id = %user_id, device_id = %device_id, "device revoked");
        Ok(())
    }

    /// List audit log records with pagination.
    pub async fn list_audit_logs(
        &self,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<crate::audit::AuditRecord>, IdentityError> {
        if let Some(audit) = &self.audit {
            Ok(audit.list(limit, offset).await?)
        } else {
            Ok(vec![])
        }
    }
}

// ============================================================================
// Token helpers
// ============================================================================

/// Generate a cryptographically random 32-byte bearer token.
///
/// Returns `(raw_token_hex, sha256_hash_hex)`. Only the hash is stored.
fn generate_token() -> (String, String) {
    use rand::TryRng;
    let mut bytes = [0u8; 32];
    rand::rng()
        .try_fill_bytes(&mut bytes)
        .unwrap_or_else(|error| match error {});
    let raw = hex::encode(bytes);
    let hash = hash_token(&raw);
    (raw, hash)
}

/// SHA-256 hash of a raw token string (hex output).
fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

// ============================================================================
// Result types
// ============================================================================

/// Returned from the first step of registration.
#[derive(Debug)]
pub struct BeginRegistrationResult {
    pub user_id: UserId,
    pub device_id: crate::domain::device::DeviceId,
    /// JSON to send to the client authenticator.
    pub options_json: String,
    /// Server-side challenge state — persist until `finish_registration`.
    pub state_json: String,
}

/// Returned from the second step of registration.
#[derive(Debug)]
pub struct FinishRegistrationResult {
    pub session_id: crate::domain::session::SessionId,
    /// Opaque bearer token. Send to client; never persist.
    pub bearer_token: String,
    pub expires_at: chrono::DateTime<Utc>,
}

/// Returned from the first step of authentication.
#[derive(Debug)]
pub struct BeginAuthenticationResult {
    /// JSON to send to the client authenticator.
    pub options_json: String,
    /// Server-side challenge state — persist until `finish_authentication`.
    pub state_json: String,
}

/// Returned from the second step of authentication.
#[derive(Debug)]
pub struct FinishAuthenticationResult {
    pub session_id: crate::domain::session::SessionId,
    /// Opaque bearer token. Send to client; never persist.
    pub bearer_token: String,
    pub expires_at: chrono::DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::device::DeviceId;
    use crate::domain::session::SessionId;
    use crate::domain::user::UserStatus;
    use crate::webauthn::WebAuthnConfig;
    use async_trait::async_trait;
    use std::collections::HashMap;
    use std::sync::Mutex;

    // --- Mock Repositories ---

    #[derive(Default)]
    struct MockUserRepository {
        users: Mutex<HashMap<UserId, User>>,
    }

    #[async_trait]
    impl UserRepository for MockUserRepository {
        async fn create(&self, user: &User) -> Result<(), RepositoryError> {
            let mut store = self.users.lock().unwrap();
            if store.contains_key(&user.id) {
                return Err(RepositoryError::Conflict("user exists".to_string()));
            }
            store.insert(user.id, user.clone());
            Ok(())
        }

        async fn find_by_id(&self, id: UserId) -> Result<User, RepositoryError> {
            let store = self.users.lock().unwrap();
            store.get(&id).cloned().ok_or(RepositoryError::NotFound)
        }

        async fn update_status(
            &self,
            id: UserId,
            status: UserStatus,
        ) -> Result<(), RepositoryError> {
            let mut store = self.users.lock().unwrap();
            if let Some(user) = store.get_mut(&id) {
                user.status = status;
                Ok(())
            } else {
                Err(RepositoryError::NotFound)
            }
        }
    }

    #[derive(Default)]
    struct MockDeviceRepository {
        devices: Mutex<HashMap<DeviceId, Device>>,
    }

    #[async_trait]
    impl DeviceRepository for MockDeviceRepository {
        async fn create(&self, device: &Device) -> Result<(), RepositoryError> {
            self.devices
                .lock()
                .unwrap()
                .insert(device.id, device.clone());
            Ok(())
        }

        async fn find_by_id(&self, id: DeviceId) -> Result<Device, RepositoryError> {
            self.devices
                .lock()
                .unwrap()
                .get(&id)
                .cloned()
                .ok_or(RepositoryError::NotFound)
        }

        async fn list_for_user(&self, user_id: UserId) -> Result<Vec<Device>, RepositoryError> {
            let store = self.devices.lock().unwrap();
            Ok(store
                .values()
                .filter(|d| d.user_id == user_id)
                .cloned()
                .collect())
        }

        async fn activate(
            &self,
            id: DeviceId,
            _pubkey: Option<String>,
            _aaguid: String,
        ) -> Result<(), RepositoryError> {
            let mut store = self.devices.lock().unwrap();
            if let Some(d) = store.get_mut(&id) {
                d.activate(None, "none".to_string());
                Ok(())
            } else {
                Err(RepositoryError::NotFound)
            }
        }

        async fn record_use(&self, id: DeviceId) -> Result<(), RepositoryError> {
            let mut store = self.devices.lock().unwrap();
            if let Some(d) = store.get_mut(&id) {
                d.record_use();
                Ok(())
            } else {
                Err(RepositoryError::NotFound)
            }
        }

        async fn revoke(&self, id: DeviceId) -> Result<(), RepositoryError> {
            let mut store = self.devices.lock().unwrap();
            if let Some(d) = store.get_mut(&id) {
                d.revoke();
                Ok(())
            } else {
                Err(RepositoryError::NotFound)
            }
        }
    }

    #[derive(Default)]
    struct MockSessionRepository {
        sessions: Mutex<HashMap<SessionId, Session>>,
    }

    #[async_trait]
    impl SessionRepository for MockSessionRepository {
        async fn create(&self, session: &Session) -> Result<(), RepositoryError> {
            self.sessions
                .lock()
                .unwrap()
                .insert(session.id, session.clone());
            Ok(())
        }

        async fn find_by_id(&self, id: SessionId) -> Result<Session, RepositoryError> {
            self.sessions
                .lock()
                .unwrap()
                .get(&id)
                .cloned()
                .ok_or(RepositoryError::NotFound)
        }

        async fn find_by_token_hash(&self, hash: &str) -> Result<Session, RepositoryError> {
            let store = self.sessions.lock().unwrap();
            store
                .values()
                .find(|s| s.token_hash == hash)
                .cloned()
                .ok_or(RepositoryError::NotFound)
        }

        async fn revoke(&self, id: SessionId) -> Result<(), RepositoryError> {
            let mut store = self.sessions.lock().unwrap();
            if let Some(s) = store.get_mut(&id) {
                s.revoke();
                Ok(())
            } else {
                Err(RepositoryError::NotFound)
            }
        }

        async fn revoke_all_for_user(&self, user_id: UserId) -> Result<u64, RepositoryError> {
            let mut store = self.sessions.lock().unwrap();
            let mut count = 0;
            for s in store.values_mut() {
                if s.user_id == user_id && !s.revoked {
                    s.revoke();
                    count += 1;
                }
            }
            Ok(count)
        }
    }

    fn test_webauthn() -> Arc<WebAuthnManager> {
        let config = WebAuthnConfig {
            rp_id: "localhost".to_string(),
            rp_name: "Test RP".to_string(),
            rp_origin: url::Url::parse("http://localhost:8080").unwrap(),
        };
        Arc::new(WebAuthnManager::new(&config).unwrap())
    }

    fn build_service() -> (
        IdentityService,
        Arc<MockUserRepository>,
        Arc<MockDeviceRepository>,
        Arc<MockSessionRepository>,
    ) {
        let users = Arc::new(MockUserRepository::default());
        let devices = Arc::new(MockDeviceRepository::default());
        let sessions = Arc::new(MockSessionRepository::default());
        let service = IdentityService::new(
            users.clone(),
            devices.clone(),
            sessions.clone(),
            test_webauthn(),
        );
        (service, users, devices, sessions)
    }

    #[test]
    fn test_error_conversions_and_display() {
        let err1: IdentityError = RepositoryError::NotFound.into();
        assert!(matches!(err1, IdentityError::NotFound));

        let err2: IdentityError = RepositoryError::Conflict("duplicate email".to_string()).into();
        assert_eq!(format!("{err2}"), "conflict: duplicate email");

        assert_eq!(
            format!("{}", IdentityError::UserNotActive),
            "user is not active"
        );
        assert_eq!(
            format!("{}", IdentityError::InvalidSession),
            "session is invalid or expired"
        );
    }

    #[test]
    fn test_token_helpers() {
        let (raw, hash) = generate_token();
        assert_eq!(raw.len(), 64);
        assert_eq!(hash.len(), 64);
        assert_eq!(hash_token(&raw), hash);
    }

    #[tokio::test]
    async fn test_begin_registration_flow() {
        let (service, users, devices, _) = build_service();
        let res = service
            .begin_registration(Some("Bob".to_string()), "Bob's Phone".to_string())
            .await
            .unwrap();

        assert_eq!(users.users.lock().unwrap().len(), 1);
        assert_eq!(devices.devices.lock().unwrap().len(), 1);
        assert!(res.options_json.contains("publicKey"));
    }

    #[tokio::test]
    async fn test_finish_registration_fails_on_active_user() {
        let (service, users, _, _) = build_service();
        let user = User::new(Some("Active User".to_string()));
        users.create(&user).await.unwrap();
        users
            .update_status(user.id, UserStatus::Active)
            .await
            .unwrap();

        let device_id = DeviceId::new();
        let res = service
            .finish_registration(user.id, device_id, "{}", "{}", None, None)
            .await;

        assert!(matches!(res, Err(IdentityError::Conflict(_))));
    }

    #[tokio::test]
    async fn test_begin_authentication_fails_for_pending_user() {
        let (service, users, _, _) = build_service();
        let user = User::new(Some("Pending User".to_string()));
        users.create(&user).await.unwrap();

        let res = service.begin_authentication(user.id, vec![]).await;
        assert!(matches!(res, Err(IdentityError::UserNotActive)));
    }

    #[tokio::test]
    async fn test_begin_authentication_succeeds_for_active_user() {
        let (service, users, _, _) = build_service();
        let user = User::new(Some("Active User".to_string()));
        users.create(&user).await.unwrap();
        users
            .update_status(user.id, UserStatus::Active)
            .await
            .unwrap();

        let res = service.begin_authentication(user.id, vec![]).await.unwrap();
        assert!(res.options_json.contains("publicKey"));
    }

    #[tokio::test]
    async fn test_session_validation_and_revocation() {
        let (service, users, _, sessions) = build_service();
        let user = User::new(Some("Carol".to_string()));
        users.create(&user).await.unwrap();
        users
            .update_status(user.id, UserStatus::Active)
            .await
            .unwrap();

        let (raw_token, token_hash) = generate_token();
        let session = Session::new(
            user.id,
            None,
            token_hash,
            Utc::now() + Duration::hours(1),
            None,
            None,
        );
        sessions.create(&session).await.unwrap();

        // Validate session
        let (val_sess, val_user) = service.validate_session(&raw_token).await.unwrap();
        assert_eq!(val_sess.id, session.id);
        assert_eq!(val_user.id, user.id);

        // Revoke session
        service.revoke_session(session.id).await.unwrap();

        // Validate session after revocation fails
        let res = service.validate_session(&raw_token).await;
        assert!(matches!(res, Err(IdentityError::InvalidSession)));
    }

    #[tokio::test]
    async fn test_device_list_and_revoke() {
        let (service, users, devices, _) = build_service();
        let user1 = User::new(None);
        let user2 = User::new(None);
        users.create(&user1).await.unwrap();
        users.create(&user2).await.unwrap();

        let dev1 = Device::new(user1.id, "Laptop".to_string());
        let dev2 = Device::new(user2.id, "Phone".to_string());
        devices.create(&dev1).await.unwrap();
        devices.create(&dev2).await.unwrap();

        let list1 = service.list_devices(user1.id).await.unwrap();
        assert_eq!(list1.len(), 1);

        // Attempting to revoke user2's device with user1's ID fails
        let res = service.revoke_device(user1.id, dev2.id).await;
        assert!(matches!(res, Err(IdentityError::NotFound)));

        // Revoking own device succeeds
        service.revoke_device(user1.id, dev1.id).await.unwrap();
        let updated = devices.find_by_id(dev1.id).await.unwrap();
        assert_eq!(updated.status, crate::domain::device::DeviceStatus::Revoked);
    }

    #[tokio::test]
    async fn test_list_audit_logs_without_audit_repo() {
        let (service, _, _, _) = build_service();
        let logs = service.list_audit_logs(10, 0).await.unwrap();
        assert!(logs.is_empty());
    }
}
