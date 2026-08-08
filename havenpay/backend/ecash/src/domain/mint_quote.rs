//! Mint Quote domain model (NUT-04).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "VARCHAR", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum MintQuoteState {
    Pending,
    Paid,
    Issued,
}

impl std::fmt::Display for MintQuoteState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Pending => write!(f, "pending"),
            Self::Paid => write!(f, "paid"),
            Self::Issued => write!(f, "issued"),
        }
    }
}

impl std::str::FromStr for MintQuoteState {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "pending" => Ok(Self::Pending),
            "paid" => Ok(Self::Paid),
            "issued" => Ok(Self::Issued),
            other => Err(format!("unknown quote state: {other}")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MintQuote {
    pub id: Uuid,
    pub amount_sats: u64,
    pub fee_sats: u64,
    pub net_sats: u64,
    pub payment_hash: String,
    pub bolt11: String,
    pub state: MintQuoteState,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

impl MintQuote {
    pub fn new(
        amount_sats: u64,
        fee_percent: u64,
        payment_hash: String,
        bolt11: String,
        ttl_secs: u64,
    ) -> Self {
        let fee_sats = (amount_sats * fee_percent) / 100;
        let net_sats = amount_sats - fee_sats;
        let now = Utc::now();
        let expires_at = now + chrono::Duration::seconds(ttl_secs as i64);

        Self {
            id: Uuid::new_v4(),
            amount_sats,
            fee_sats,
            net_sats,
            payment_hash,
            bolt11,
            state: MintQuoteState::Pending,
            created_at: now,
            expires_at,
        }
    }
}
