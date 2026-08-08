//! Melt Quote domain model (NUT-05).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "VARCHAR", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum MeltQuoteState {
    Pending,
    Paid,
    Failed,
}

impl std::fmt::Display for MeltQuoteState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Pending => write!(f, "pending"),
            Self::Paid => write!(f, "paid"),
            Self::Failed => write!(f, "failed"),
        }
    }
}

impl std::str::FromStr for MeltQuoteState {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "pending" => Ok(Self::Pending),
            "paid" => Ok(Self::Paid),
            "failed" => Ok(Self::Failed),
            other => Err(format!("unknown melt quote state: {other}")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeltQuote {
    pub id: Uuid,
    pub amount_sats: u64,
    pub fee_reserve_sats: u64,
    pub bolt11: String,
    pub state: MeltQuoteState,
    pub payment_preimage: Option<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

impl MeltQuote {
    pub fn new(
        amount_sats: u64,
        fee_reserve_sats: u64,
        bolt11: String,
        ttl_secs: u64,
    ) -> Self {
        let now = Utc::now();
        let expires_at = now + chrono::Duration::seconds(ttl_secs as i64);

        Self {
            id: Uuid::new_v4(),
            amount_sats,
            fee_reserve_sats,
            bolt11,
            state: MeltQuoteState::Pending,
            payment_preimage: None,
            created_at: now,
            expires_at,
        }
    }
}
