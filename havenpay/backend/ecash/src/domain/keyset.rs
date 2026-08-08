//! Keyset domain model (NUT-01, NUT-02).

use std::collections::BTreeMap;
use chrono::{DateTime, Utc};
use k256::{PublicKey, SecretKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeysetId(pub String);

impl std::fmt::Display for KeysetId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Public representation of a mint keyset.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Keyset {
    pub id: KeysetId,
    pub unit: String,
    pub active: bool,
    pub denomination_pubkeys: BTreeMap<u64, String>, // denomination (sats) -> hex public key
    pub created_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
}

/// Full mint signing keyset with secret keys.
#[derive(Clone)]
pub struct MintKeyset {
    pub keyset: Keyset,
    pub denomination_privkeys: BTreeMap<u64, SecretKey>,
}

impl MintKeyset {
    /// Derive a keyset from master seed and list of supported denominations (in sats).
    pub fn derive_from_seed(
        seed: &[u8],
        unit: &str,
        denominations: &[u64],
    ) -> Self {
        let mut privkeys = BTreeMap::new();
        let mut pubkeys = BTreeMap::new();
        let mut hasher_input = Vec::new();

        for &denom in denominations {
            let mut h = Sha256::new();
            h.update(seed);
            h.update(b"cashu_keyset_v1_denom_");
            h.update(denom.to_be_bytes());
            let privkey_bytes: [u8; 32] = h.finalize().into();

            let sk = SecretKey::from_slice(&privkey_bytes).expect("derived 32-byte secret key");
            let pk = sk.public_key();
            let pk_hex = hex::encode(pk.to_sec1_bytes());

            hasher_input.extend_from_slice(pk.to_sec1_bytes().as_ref());

            privkeys.insert(denom, sk);
            pubkeys.insert(denom, pk_hex);
        }

        // Derivation of Keyset ID: 00 + first 14 hex chars of SHA256 of concatenated public keys
        let mut id_hasher = Sha256::new();
        id_hasher.update(&hasher_input);
        let id_hash = hex::encode(id_hasher.finalize());
        let id_str = format!("00{}", &id_hash[..14]);
        let id = KeysetId(id_str);

        let keyset = Keyset {
            id,
            unit: unit.to_string(),
            active: true,
            denomination_pubkeys: pubkeys,
            created_at: Utc::now(),
            expires_at: None,
        };

        Self {
            keyset,
            denomination_privkeys: privkeys,
        }
    }

    pub fn get_privkey(&self, amount: u64) -> Option<&SecretKey> {
        self.denomination_privkeys.get(&amount)
    }

    pub fn get_pubkey(&self, amount: u64) -> Option<&String> {
        self.keyset.denomination_pubkeys.get(&amount)
    }
}
