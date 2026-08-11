// Copyright (c) 2026 HavenPay Technologies Limited

//! Fee policy rules and approval threshold evaluation domain logic.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PolicyRuleId(pub Uuid);

/// Policy rule defining fee basis points and multi-admin approval thresholds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyRule {
    pub id: PolicyRuleId,
    pub rule_name: String,
    pub min_amount_msat: u64,
    pub max_amount_msat: Option<u64>,
    pub fee_basis_points: u32, // e.g. 100 = 1.00%
    pub requires_approval: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl PolicyRule {
    pub fn new(
        rule_name: String,
        min_amount_msat: u64,
        max_amount_msat: Option<u64>,
        fee_basis_points: u32,
        requires_approval: bool,
    ) -> Self {
        Self {
            id: PolicyRuleId(Uuid::new_v4()),
            rule_name,
            min_amount_msat,
            max_amount_msat,
            fee_basis_points,
            requires_approval,
            created_at: chrono::Utc::now(),
        }
    }

    /// Check if this rule applies to a transaction of `amount_msat`.
    pub fn matches(&self, amount_msat: u64) -> bool {
        if amount_msat < self.min_amount_msat {
            return false;
        }
        if let Some(max) = self.max_amount_msat {
            if amount_msat > max {
                return false;
            }
        }
        true
    }

    /// Calculate fee in millisatoshis for `amount_msat`.
    pub fn calculate_fee_msat(&self, amount_msat: u64) -> u64 {
        (amount_msat * self.fee_basis_points as u64) / 10_000
    }
}
