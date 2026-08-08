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

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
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
                credential_id: URL_SAFE_NO_PAD.encode(passkey.cred_id()),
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
            let cred_id = URL_SAFE_NO_PAD.encode(stored_passkey.cred_id());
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
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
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
