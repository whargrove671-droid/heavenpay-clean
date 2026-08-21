// Copyright (c) 2026 HavenPay Technologies Limited

//! Money value object — minor-unit arithmetic (no floating-point rounding errors).

use serde::{Deserialize, Serialize};

/// Arithmetic errors for monetary operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MoneyError {
    #[error("arithmetic overflow in monetary operation")]
    Overflow,
}

/// Immutable minor-unit monetary amount (e.g., Satoshis, Cents).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Money {
    pub amount_minor: i64,
}

impl Money {
    pub fn new(amount_minor: i64) -> Self {
        Self { amount_minor }
    }

    pub fn zero() -> Self {
        Self { amount_minor: 0 }
    }

    pub fn is_positive(&self) -> bool {
        self.amount_minor > 0
    }

    pub fn add(&self, other: Self) -> Result<Money, MoneyError> {
        self.amount_minor
            .checked_add(other.amount_minor)
            .map(|v| Self { amount_minor: v })
            .ok_or(MoneyError::Overflow)
    }

    pub fn sub(&self, other: Self) -> Result<Money, MoneyError> {
        self.amount_minor
            .checked_sub(other.amount_minor)
            .map(|v| Self { amount_minor: v })
            .ok_or(MoneyError::Overflow)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_minor_unit_arithmetic() {
        let m1 = Money::new(100);
        let m2 = Money::new(50);
        assert_eq!(m1.add(m2).unwrap().amount_minor, 150);
        assert_eq!(m1.sub(m2).unwrap().amount_minor, 50);
    }

    #[test]
    fn money_add_overflow_returns_error() {
        let m1 = Money::new(i64::MAX);
        let m2 = Money::new(1);
        assert_eq!(m1.add(m2), Err(MoneyError::Overflow));
    }

    #[test]
    fn money_sub_overflow_returns_error() {
        let m1 = Money::new(i64::MIN);
        let m2 = Money::new(1);
        assert_eq!(m1.sub(m2), Err(MoneyError::Overflow));
    }
}
