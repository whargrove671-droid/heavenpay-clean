// Copyright (c) 2026 HavenPay Technologies Limited

#![no_main]

use libfuzzer_sys::fuzz_target;
use havenpay_ledger::domain::money::{Currency, Money};

fuzz_target!(|data: &[u8]| {
    if data.len() >= 16 {
        let val1 = i64::from_le_bytes(data[0..8].try_into().unwrap());
        let val2 = i64::from_le_bytes(data[8..16].try_into().unwrap());

        // Test Money creation and currency invariance
        if let Ok(m1) = Money::new(val1, Currency::Btc) {
            if let Ok(m2) = Money::new(val2, Currency::Btc) {
                // Test checked addition and subtraction against overflow
                let _add = m1.checked_add(&m2);
                let _sub = m1.checked_sub(&m2);
            }
        }

        // Test satoshi / millisatoshi conversions
        let raw_u64 = u64::from_le_bytes(data[0..8].try_into().unwrap());
        let _sats = Money::from_sats(raw_u64, Currency::Btc);
        let _msats = Money::from_millisats(raw_u64, Currency::Btc);
    }
});
