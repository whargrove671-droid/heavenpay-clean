// Copyright (c) 2026 HavenPay Technologies Limited

//! Money value object — minor-unit arithmetic (no floating-point rounding errors).

use serde::{Deserialize, Serialize};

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

    pub fn add(&self, other: Self) -> Self {
        Self {
            amount_minor: self.amount_minor + other.amount_minor,
        }
    }

    pub fn sub(&self, other: Self) -> Self {
        Self {
            amount_minor: self.amount_minor - other.amount_minor,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_minor_unit_arithmetic() {
        let m1 = Money::new(100);
        let m2 = Money::new(50);
        assert_eq!(m1.add(m2).amount_minor, 150);
        assert_eq!(m1.sub(m2).amount_minor, 50);
    }
}
