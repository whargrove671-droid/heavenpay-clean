//! Token, Proof, BlindedMessage, and BlindSignature models (NUT-00).

use serde::{Deserialize, Serialize};

use super::keyset::KeysetId;

/// Blinded secret message sent to mint for signing (B_).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(non_snake_case)]
pub struct BlindedMessage {
    pub amount: u64,
    pub id: KeysetId,
    /// B_ hex-encoded compressed secp256k1 point
    pub B_: String,
}

/// Blind signature response from mint (C_).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(non_snake_case)]
pub struct BlindSignature {
    pub amount: u64,
    pub id: KeysetId,
    /// C_ hex-encoded compressed secp256k1 point
    pub C_: String,
}

/// Cashu Proof presented for token redemption / melt / swap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(non_snake_case)]
pub struct Proof {
    pub amount: u64,
    pub id: KeysetId,
    /// Unblinded secret string x
    pub secret: String,
    /// Unblinded signature C (hex-encoded compressed secp256k1 point)
    pub C: String,
}

/// Cashu Token wrapper (V3 format).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenV3 {
    pub token: Vec<TokenEntry>,
    pub memo: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenEntry {
    pub mint: String,
    pub proofs: Vec<Proof>,
}

/// Helper function to breakdown an amount into standard powers-of-2 denominations.
pub fn split_into_denominations(amount: u64, available_denoms: &[u64]) -> Vec<u64> {
    let mut remaining = amount;
    let mut result = Vec::new();
    let mut sorted_denoms = available_denoms.to_vec();
    sorted_denoms.sort_by(|a, b| b.cmp(a)); // sort descending

    for &d in &sorted_denoms {
        while remaining >= d {
            result.push(d);
            remaining -= d;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_denominations() {
        let denoms = vec![1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096];
        let result = split_into_denominations(99, &denoms);
        assert_eq!(result, vec![64, 32, 2, 1]);
        assert_eq!(result.iter().sum::<u64>(), 99);
    }
}
