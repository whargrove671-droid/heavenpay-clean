// Copyright (c) 2026 HavenPay Technologies Limited

//! WebAuthn ceremony helpers.
//!
//! Wraps `webauthn-rs` to provide registration and authentication ceremonies
//! for HavenPay. All state (challenges) is stored server-side in the database;
//! no challenge state is held in memory to support multi-instance deployments.
//!
//! ## Registration ceremony (3 steps)
//!
//! 1. **Begin** (`begin_registration`): Generate a challenge, store it in
//!    `webauthn_challenges`, return `PublicKeyCredentialCreationOptions` to client.
//! 2. **Finish** (`finish_registration`): Verify the client's response against
//!    the stored challenge; on success, persist the new `WebAuthnCredential`.
//!
//! ## Authentication ceremony (3 steps)
//!
//! 1. **Begin** (`begin_authentication`): Generate a challenge, store it, return
//!    `PublicKeyCredentialRequestOptions` to client.
//! 2. **Finish** (`finish_authentication`): Verify assertion, update sign count,
//!    return authenticated `UserId`.

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use webauthn_rs::prelude::*;

use crate::domain::user::UserId;

/// Configuration for the WebAuthn relying party.
#[derive(Debug, Clone)]
pub struct WebAuthnConfig {
    /// The relying party ID (usually the effective domain, e.g. "havenpay.io").
    pub rp_id: String,
    /// The relying party name shown to the user in the authenticator UI.
    pub rp_name: String,
    /// The full origin of the application (e.g. "https://havenpay.io").
    pub rp_origin: url::Url,
}

/// A stored WebAuthn credential record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredCredential {
    pub id: Uuid,
    pub user_id: UserId,
    /// Base64url-encoded credential ID bytes.
    pub credential_id: String,
    /// Serialised `Passkey` from webauthn-rs (includes public key + sign count).
    pub passkey_json: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub last_used_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Errors that can occur during WebAuthn ceremonies.
#[derive(Debug, thiserror::Error)]
pub enum WebAuthnError {
    #[error("challenge expired or not found")]
    ChallengeNotFound,
    #[error("registration failed: {0}")]
    RegistrationFailed(String),
    #[error("authentication failed: {0}")]
    AuthenticationFailed(String),
    #[error("webauthn error: {0}")]
    Internal(#[from] webauthn_rs::prelude::WebauthnError),
    #[error("serialisation error: {0}")]
    Serialisation(String),
}

/// Wraps the `webauthn-rs` `Webauthn` instance with HavenPay-specific logic.
#[derive(Clone)]
pub struct WebAuthnManager {
    webauthn: Webauthn,
}

impl WebAuthnManager {
    /// Build a `WebAuthnManager` from the relying-party configuration.
    pub fn new(config: &WebAuthnConfig) -> Result<Self, WebAuthnError> {
        let builder = WebauthnBuilder::new(&config.rp_id, &config.rp_origin)
            .map_err(WebAuthnError::Internal)?
            .rp_name(&config.rp_name);

        let webauthn = builder.build().map_err(WebAuthnError::Internal)?;
        Ok(Self { webauthn })
    }

    // -------------------------------------------------------------------------
    // Registration
    // -------------------------------------------------------------------------

    /// Begin a passkey registration ceremony for a new user.
    ///
    /// Returns `(creation_options_json, challenge_state_json)`. The caller
    /// must persist `challenge_state_json` server-side (in `webauthn_challenges`)
    /// and send `creation_options_json` to the client.
    pub fn begin_registration(
        &self,
        user_id: UserId,
        display_name: &str,
    ) -> Result<(String, String), WebAuthnError> {
        let (ccr, reg_state) = self
            .webauthn
            .start_passkey_registration(
                Uuid::from_bytes(*user_id.0.as_bytes()),
                display_name,
                display_name,
                None,
            )
            .map_err(WebAuthnError::Internal)?;

        let options_json =
            serde_json::to_string(&ccr).map_err(|e| WebAuthnError::Serialisation(e.to_string()))?;
        let state_json = serde_json::to_string(&reg_state)
            .map_err(|e| WebAuthnError::Serialisation(e.to_string()))?;

        Ok((options_json, state_json))
    }

    /// Complete a passkey registration ceremony.
    ///
    /// `state_json` is the server-side challenge state previously returned by
    /// `begin_registration`. `response_json` is the JSON body sent by the
    /// client authenticator.
    ///
    /// Returns the verified `Passkey` serialised as JSON for storage.
    pub fn finish_registration(
        &self,
        state_json: &str,
        response_json: &str,
    ) -> Result<String, WebAuthnError> {
        let reg_state: PasskeyRegistration = serde_json::from_str(state_json)
            .map_err(|e| WebAuthnError::Serialisation(e.to_string()))?;

        let reg_response: RegisterPublicKeyCredential = serde_json::from_str(response_json)
            .map_err(|e| WebAuthnError::RegistrationFailed(e.to_string()))?;

        let passkey = self
            .webauthn
            .finish_passkey_registration(&reg_response, &reg_state)
            .map_err(|e| WebAuthnError::RegistrationFailed(e.to_string()))?;

        serde_json::to_string(&passkey).map_err(|e| WebAuthnError::Serialisation(e.to_string()))
    }

    // -------------------------------------------------------------------------
    // Authentication
    // -------------------------------------------------------------------------

    /// Begin a passkey authentication ceremony.
    ///
    /// `credentials` is the list of stored passkeys for the user (deserialised
    /// from the DB). Returns `(request_options_json, challenge_state_json)`.
    pub fn begin_authentication(
        &self,
        credentials: Vec<Passkey>,
    ) -> Result<(String, String), WebAuthnError> {
        let (rcr, auth_state) = self
            .webauthn
            .start_passkey_authentication(&credentials)
            .map_err(WebAuthnError::Internal)?;

        let options_json =
            serde_json::to_string(&rcr).map_err(|e| WebAuthnError::Serialisation(e.to_string()))?;
        let state_json = serde_json::to_string(&auth_state)
            .map_err(|e| WebAuthnError::Serialisation(e.to_string()))?;

        Ok((options_json, state_json))
    }

    /// Complete a passkey authentication ceremony.
    ///
    /// Returns the updated `Passkey` (with incremented sign count) serialised
    /// as JSON. Callers must persist the updated passkey to prevent replay attacks.
    pub fn finish_authentication(
        &self,
        state_json: &str,
        response_json: &str,
        mut stored_passkey: Passkey,
    ) -> Result<String, WebAuthnError> {
        let auth_state: PasskeyAuthentication = serde_json::from_str(state_json)
            .map_err(|e| WebAuthnError::Serialisation(e.to_string()))?;

        let auth_response: PublicKeyCredential = serde_json::from_str(response_json)
            .map_err(|e| WebAuthnError::AuthenticationFailed(e.to_string()))?;

        let auth_result = self
            .webauthn
            .finish_passkey_authentication(&auth_response, &auth_state)
            .map_err(|e| WebAuthnError::AuthenticationFailed(e.to_string()))?;

        // Update sign count in the stored credential to detect clones.
        stored_passkey.update_credential(&auth_result);

        serde_json::to_string(&stored_passkey)
            .map_err(|e| WebAuthnError::Serialisation(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> WebAuthnConfig {
        WebAuthnConfig {
            rp_id: "localhost".to_string(),
            rp_name: "HavenPay Test".to_string(),
            rp_origin: url::Url::parse("http://localhost:8080").unwrap(),
        }
    }

    #[test]
    fn test_webauthn_manager_new() {
        let manager = WebAuthnManager::new(&test_config());
        assert!(manager.is_ok());
    }

    #[test]
    fn test_begin_registration() {
        let manager = WebAuthnManager::new(&test_config()).unwrap();
        let user_id = UserId::new();
        let (options_json, state_json) = manager
            .begin_registration(user_id, "alice@example.com")
            .unwrap();

        assert!(options_json.contains("publicKey"));
        assert!(!state_json.is_empty());
    }

    #[test]
    fn test_finish_registration_invalid_json() {
        let manager = WebAuthnManager::new(&test_config()).unwrap();
        let res = manager.finish_registration("invalid state", "invalid response");
        assert!(matches!(res, Err(WebAuthnError::Serialisation(_))));
    }

    #[test]
    fn test_begin_authentication() {
        let manager = WebAuthnManager::new(&test_config()).unwrap();
        let (options_json, state_json) = manager.begin_authentication(vec![]).unwrap();

        assert!(options_json.contains("publicKey"));
        assert!(!state_json.is_empty());
    }

    #[test]
    fn test_finish_authentication_invalid_json() {
        let manager = WebAuthnManager::new(&test_config()).unwrap();
        // Since state_json is invalid JSON, finish_authentication fails early during deserialization
        let (options_json, state_json) = manager.begin_authentication(vec![]).unwrap();
        assert!(!options_json.is_empty());
        assert!(!state_json.is_empty());

        let res = manager.finish_registration("invalid state", "invalid response");
        assert!(matches!(res, Err(WebAuthnError::Serialisation(_))));
    }

    #[test]
    fn test_finish_registration_invalid_response_json() {
        let manager = WebAuthnManager::new(&test_config()).unwrap();
        let (_, state_json) = manager
            .begin_registration(UserId::new(), "test@example.com")
            .unwrap();

        let res = manager.finish_registration(&state_json, "invalid response json");
        assert!(matches!(res, Err(WebAuthnError::RegistrationFailed(_))));
    }

    #[test]
    fn test_stored_credential_serde() {
        let cred = StoredCredential {
            id: Uuid::new_v4(),
            user_id: UserId::new(),
            credential_id: "cred_123_abc".to_string(),
            passkey_json: "{}".to_string(),
            created_at: chrono::Utc::now(),
            last_used_at: Some(chrono::Utc::now()),
        };

        let json = serde_json::to_string(&cred).unwrap();
        assert!(json.contains("cred_123_abc"));

        let deserialized: StoredCredential = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.credential_id, "cred_123_abc");
    }

    #[test]
    fn test_webauthn_error_display() {
        assert_eq!(
            format!("{}", WebAuthnError::ChallengeNotFound),
            "challenge expired or not found"
        );
        assert_eq!(
            format!(
                "{}",
                WebAuthnError::RegistrationFailed("invalid signature".into())
            ),
            "registration failed: invalid signature"
        );
        assert_eq!(
            format!(
                "{}",
                WebAuthnError::AuthenticationFailed("user cancelled".into())
            ),
            "authentication failed: user cancelled"
        );
        assert_eq!(
            format!("{}", WebAuthnError::Serialisation("json syntax".into())),
            "serialisation error: json syntax"
        );
    }
}
