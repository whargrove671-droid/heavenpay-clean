//! Blind Diffie-Hellman Key Exchange (BDHKE) for Cashu Protocol (NUT-00).
//!
//! Cryptographic scheme:
//! 1. Hash to curve: Y = HashToCurve(secret)
//! 2. Blinding (client): B_ = Y + r * G
//! 3. Blind signing (mint): C_ = k * B_
//! 4. Unblinding (client): C = C_ - r * K  (where K = k * G)
//! 5. Mint verification: C == k * Y

use k256::{
    elliptic_curve::group::GroupEncoding, elliptic_curve::PrimeField, ProjectivePoint, PublicKey,
    Scalar,
};
use sha2::{Digest, Sha256};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("invalid point encoding: {0}")]
    InvalidPoint(String),
    #[error("invalid scalar: {0}")]
    InvalidScalar(String),
    #[error("verification failed: unblinded signature does not match secret")]
    VerificationFailed,
}

/// Map secret bytes to a point Y on secp256k1 according to Cashu NUT-00 (HashToCurve).
pub fn hash_to_curve(secret: &[u8]) -> Result<ProjectivePoint, CryptoError> {
    let domain_prefix = b"Secp256k1_HashToCurve_Cashu_";
    let mut msg = Vec::with_capacity(domain_prefix.len() + secret.len());
    msg.extend_from_slice(domain_prefix);
    msg.extend_from_slice(secret);

    let mut hash = Sha256::digest(&msg);
    loop {
        let mut compressed = [0u8; 33];
        compressed[0] = 0x02; // Compressed SEC1 prefix with even y
        compressed[1..33].copy_from_slice(&hash);

        if let Ok(pubkey) = PublicKey::from_sec1_bytes(&compressed) {
            return Ok(pubkey.to_projective());
        }

        hash = Sha256::digest(hash);
    }
}

/// Client: Blind secret message `x` with random scalar `r`.
/// Returns `(B_, r)`.
pub fn blind_message(secret: &[u8], r: &Scalar) -> Result<(ProjectivePoint, Scalar), CryptoError> {
    let y = hash_to_curve(secret)?;
    let b_prime = y + (ProjectivePoint::GENERATOR * r);
    Ok((b_prime, *r))
}

/// Mint: Sign blinded message `B_` using private key `k`.
/// Returns `C_ = k * B_`.
pub fn sign_blinded(b_prime: &ProjectivePoint, k: &Scalar) -> ProjectivePoint {
    b_prime * k
}

/// Client: Unblind signature `C_` using blinding scalar `r` and mint public key `K`.
/// Returns `C = C_ - r * K`.
pub fn unblind_signature(
    c_prime: &ProjectivePoint,
    r: &Scalar,
    k_pub: &PublicKey,
) -> ProjectivePoint {
    let r_k = k_pub.to_projective() * r;
    *c_prime - r_k
}

/// Mint: Verify that unblinded signature `C` matches secret `x` signed by `k`.
/// Checks if `k * HashToCurve(secret) == C`.
pub fn verify_proof(secret: &[u8], c: &ProjectivePoint, k: &Scalar) -> bool {
    let y = match hash_to_curve(secret) {
        Ok(point) => point,
        Err(_) => return false,
    };
    let expected_c = y * k;
    expected_c.to_bytes() == c.to_bytes()
}

/// Helper: Encode projective point to hex string (compressed 33-byte format).
pub fn point_to_hex(point: &ProjectivePoint) -> String {
    let bytes = point.to_bytes();
    hex::encode(bytes)
}

/// Helper: Decode compressed hex string to projective point.
pub fn point_from_hex(hex_str: &str) -> Result<ProjectivePoint, CryptoError> {
    let bytes = hex::decode(hex_str).map_err(|e| CryptoError::InvalidPoint(e.to_string()))?;
    let pubkey =
        PublicKey::from_sec1_bytes(&bytes).map_err(|e| CryptoError::InvalidPoint(e.to_string()))?;
    Ok(pubkey.to_projective())
}

/// Helper: Encode scalar to hex.
pub fn scalar_to_hex(scalar: &Scalar) -> String {
    hex::encode(scalar.to_bytes())
}

/// Helper: Decode scalar from 32-byte hex.
pub fn scalar_from_hex(hex_str: &str) -> Result<Scalar, CryptoError> {
    let bytes = hex::decode(hex_str).map_err(|e| CryptoError::InvalidScalar(e.to_string()))?;
    if bytes.len() != 32 {
        return Err(CryptoError::InvalidScalar(
            "scalar hex must be 32 bytes".to_string(),
        ));
    }
    let mut array = [0u8; 32];
    array.copy_from_slice(&bytes);
    Option::from(Scalar::from_repr(array.into()))
        .ok_or_else(|| CryptoError::InvalidScalar("scalar out of range".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use k256::elliptic_curve::rand_core::OsRng;
    use k256::elliptic_curve::Field;
    use k256::SecretKey;

    #[test]
    fn test_bdhke_roundtrip() {
        let mut rng = OsRng;

        // 1. Secret message
        let secret = b"test_cashu_secret_123456789";

        // 2. Mint keys (k, K)
        let mint_sk = SecretKey::random(&mut rng);
        let mint_k = *mint_sk.to_nonzero_scalar();
        let mint_pub = mint_sk.public_key();

        // 3. Client blinds secret with random scalar r
        let r = Scalar::random(&mut rng);
        let (b_prime, _) = blind_message(secret, &r).unwrap();

        // 4. Mint signs blinded message C_ = k * B_
        let c_prime = sign_blinded(&b_prime, &mint_k);

        // 5. Client unblinds C = C_ - r * K
        let c = unblind_signature(&c_prime, &r, &mint_pub);

        // 6. Mint verifies proof: C == k * HashToCurve(secret)
        assert!(verify_proof(secret, &c, &mint_k));

        // 7. Verify hex roundtrips
        let hex_c = point_to_hex(&c);
        let decoded_c = point_from_hex(&hex_c).unwrap();
        assert_eq!(c.to_bytes(), decoded_c.to_bytes());
    }
}
