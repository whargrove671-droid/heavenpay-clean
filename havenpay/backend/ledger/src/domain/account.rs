// Copyright (c) 2026 HavenPay Technologies Limited

//! Account domain model for double-entry accounting ledger.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AccountId(pub Uuid);

impl std::fmt::Display for AccountId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// The 5 fundamental account types in financial double-entry accounting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountType {
    Asset,
    Liability,
    Equity,
    Revenue,
    Expense,
}

impl AccountType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Asset => "asset",
            Self::Liability => "liability",
            Self::Equity => "equity",
            Self::Revenue => "revenue",
            Self::Expense => "expense",
        }
    }
}

/// Ledger account entity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: AccountId,
    pub code: String,
    pub name: String,
    pub account_type: AccountType,
    pub currency: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl Account {
    pub fn new(code: String, name: String, account_type: AccountType, currency: String) -> Self {
        Self {
            id: AccountId(Uuid::new_v4()),
            code,
            name,
            account_type,
            currency,
            created_at: chrono::Utc::now(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_account_id_display() {
        let uuid = Uuid::new_v4();
        let id = AccountId(uuid);
        assert_eq!(format!("{id}"), uuid.to_string());
    }

    #[test]
    fn test_account_type_as_str() {
        assert_eq!(AccountType::Asset.as_str(), "asset");
        assert_eq!(AccountType::Liability.as_str(), "liability");
        assert_eq!(AccountType::Equity.as_str(), "equity");
        assert_eq!(AccountType::Revenue.as_str(), "revenue");
        assert_eq!(AccountType::Expense.as_str(), "expense");
    }

    #[test]
    fn test_account_creation() {
        let acc = Account::new(
            "1000".to_string(),
            "Cash".to_string(),
            AccountType::Asset,
            "SATS".to_string(),
        );
        assert_eq!(acc.code, "1000");
        assert_eq!(acc.name, "Cash");
        assert_eq!(acc.account_type, AccountType::Asset);
        assert_eq!(acc.currency, "SATS");
    }
}
