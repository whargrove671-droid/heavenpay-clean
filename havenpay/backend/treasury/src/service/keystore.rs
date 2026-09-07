// Copyright (c) 2026 HavenPay Technologies Limited

//! Cryptographic Hardware Security Module (HSM) / Key Vault verification service.
//!
//! Provides cryptographic proof validation (ECDSA secp256k1 / Schnorr) for treasury
//! multi-sig actions. Ensures that high-value balance payouts, policy mutations,
//! and emergency halts require authenticated cryptographic signatures from hardware
//! security modules (e.g. AWS KMS, HashiCorp Vault, or hardware signers).

use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
};

use async_trait::async_trait;
use k256::ecdsa::{signature::Verifier, Signature, VerifyingKey};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum KeystoreError {
    #[error("officer {0} is not registered in the treasury key registry")]
    OfficerNotRegistered(Uuid),
    #[error("provided public key does not match registered officer key")]
    KeyMismatch,
    #[error("invalid hex encoding: {0}")]
    InvalidHex(String),
    #[error("invalid public key format: {0}")]
    InvalidPublicKey(String),
    #[error("invalid signature format: {0}")]
    InvalidSignatureFormat(String),
    #[error("cryptographic signature verification failed: signature is invalid or forged")]
    VerificationFailed,
    #[error("key {0} has been revoked or expired")]
    KeyRevoked(String),
}

/// Registered key descriptor for an authorized treasury officer.
#[derive(Debug, Clone)]
pub struct OfficerKeyRecord {
    pub admin_id: Uuid,
    pub key_id: String,
    pub public_key_hex: String,
    pub is_active: bool,
}

/// Abstract verification provider for hardware security modules & cryptographic key vaults.
#[async_trait]
pub trait KeystoreVerifier: Send + Sync {
    async fn verify_approval_signature(
        &self,
        admin_id: Uuid,
        digest: &[u8; 32],
        signature_hex: &str,
        public_key_hex: &str,
        key_id: Option<&str>,
    ) -> Result<(), KeystoreError>;
}

/// In-memory & pluggable cryptographic keystore verifier supporting secp256k1 ECDSA / HSM signatures.
#[derive(Clone, Default)]
pub struct Secp256k1HsmVerifier {
    officer_registry: Arc<RwLock<HashMap<Uuid, Vec<OfficerKeyRecord>>>>,
}

impl Secp256k1HsmVerifier {
    pub fn new() -> Self {
        Self {
            officer_registry: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Register an authorized treasury officer public key (from HSM, Ledger, or Cloud KMS).
    pub fn register_officer_key(
        &self,
        admin_id: Uuid,
        key_id: impl Into<String>,
        public_key_hex: impl Into<String>,
    ) {
        let key_id = key_id.into();
        let public_key_hex = public_key_hex.into().to_lowercase();
        let record = OfficerKeyRecord {
            admin_id,
            key_id,
            public_key_hex,
            is_active: true,
        };

        let mut lock = self
            .officer_registry
            .write()
            .unwrap_or_else(|e| e.into_inner());
        lock.entry(admin_id).or_default().push(record);
    }
}

#[async_trait]
impl KeystoreVerifier for Secp256k1HsmVerifier {
    async fn verify_approval_signature(
        &self,
        admin_id: Uuid,
        digest: &[u8; 32],
        signature_hex: &str,
        public_key_hex: &str,
        key_id: Option<&str>,
    ) -> Result<(), KeystoreError> {
        let clean_pubkey_hex = public_key_hex.trim().to_lowercase();
        let clean_sig_hex = signature_hex.trim().to_lowercase();

        // 1. Verify officer is registered in the registry
        {
            let lock = self
                .officer_registry
                .read()
                .unwrap_or_else(|e| e.into_inner());
            let officer_keys = lock
                .get(&admin_id)
                .ok_or(KeystoreError::OfficerNotRegistered(admin_id))?;

            let matched = officer_keys.iter().find(|k| {
                k.is_active
                    && k.public_key_hex == clean_pubkey_hex
                    && key_id.is_none_or(|kid| k.key_id == kid)
            });

            if matched.is_none() {
                return Err(KeystoreError::KeyMismatch);
            }
        }

        // 2. Parse public key bytes (supports 33-byte compressed or 65-byte uncompressed secp256k1)
        let pubkey_bytes =
            hex::decode(&clean_pubkey_hex).map_err(|e| KeystoreError::InvalidHex(e.to_string()))?;
        let verifying_key = VerifyingKey::from_sec1_bytes(&pubkey_bytes)
            .map_err(|e| KeystoreError::InvalidPublicKey(e.to_string()))?;

        // 3. Parse signature (supports 64-byte compact or DER format)
        let sig_bytes =
            hex::decode(&clean_sig_hex).map_err(|e| KeystoreError::InvalidHex(e.to_string()))?;
        let signature = Signature::from_slice(&sig_bytes)
            .or_else(|_| Signature::from_der(&sig_bytes))
            .map_err(|e| KeystoreError::InvalidSignatureFormat(e.to_string()))?;

        // 4. Verify signature over the canonical 32-byte digest
        verifying_key
            .verify(digest, &signature)
            .map_err(|_| KeystoreError::VerificationFailed)?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use k256::ecdsa::{signature::Signer, SigningKey};
    use k256::elliptic_curve::rand_core::OsRng;

    #[tokio::test]
    async fn test_hsm_signature_verification_success() {
        let verifier = Secp256k1HsmVerifier::new();
        let admin_id = Uuid::new_v4();

        // Generate officer keypair simulating an HSM key
        let signing_key = SigningKey::random(&mut OsRng);
        let verifying_key = signing_key.verifying_key();
        let pubkey_hex = hex::encode(verifying_key.to_sec1_bytes());

        verifier.register_officer_key(admin_id, "hsm-slot-01", &pubkey_hex);

        let digest: [u8; 32] = [42u8; 32];
        let signature: Signature = signing_key.sign(&digest);
        let sig_hex = hex::encode(signature.to_bytes());

        let res = verifier
            .verify_approval_signature(
                admin_id,
                &digest,
                &sig_hex,
                &pubkey_hex,
                Some("hsm-slot-01"),
            )
            .await;
        assert!(res.is_ok(), "signature should be valid");
    }

    #[tokio::test]
    async fn test_hsm_signature_forgery_rejection() {
        let verifier = Secp256k1HsmVerifier::new();
        let admin_id = Uuid::new_v4();

        let signing_key = SigningKey::random(&mut OsRng);
        let pubkey_hex = hex::encode(signing_key.verifying_key().to_sec1_bytes());

        verifier.register_officer_key(admin_id, "hsm-slot-01", &pubkey_hex);

        let digest: [u8; 32] = [42u8; 32];
        let altered_digest: [u8; 32] = [99u8; 32];

        // Sign altered digest
        let signature: Signature = signing_key.sign(&altered_digest);
        let sig_hex = hex::encode(signature.to_bytes());

        // Attempt to present signature for original digest
        let res = verifier
            .verify_approval_signature(
                admin_id,
                &digest,
                &sig_hex,
                &pubkey_hex,
                Some("hsm-slot-01"),
            )
            .await;
        assert!(matches!(res, Err(KeystoreError::VerificationFailed)));
    }

    #[tokio::test]
    async fn test_unregistered_officer_rejection() {
        let verifier = Secp256k1HsmVerifier::new();
        let admin_id = Uuid::new_v4();
        let unknown_admin = Uuid::new_v4();

        let signing_key = SigningKey::random(&mut OsRng);
        let pubkey_hex = hex::encode(signing_key.verifying_key().to_sec1_bytes());

        verifier.register_officer_key(admin_id, "hsm-slot-01", &pubkey_hex);

        let digest = [1u8; 32];
        let signature: Signature = signing_key.sign(&digest);
        let sig_hex = hex::encode(signature.to_bytes());

        let res = verifier
            .verify_approval_signature(unknown_admin, &digest, &sig_hex, &pubkey_hex, None)
            .await;
        assert!(matches!(res, Err(KeystoreError::OfficerNotRegistered(_))));
    }
}
