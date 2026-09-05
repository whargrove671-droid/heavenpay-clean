// Copyright (c) 2026 HavenPay Technologies Limited

#![no_main]

use libfuzzer_sys::fuzz_target;
use havenpay_ledger::domain::money::Money;

fuzz_target!(|data: &[u8]| {
    if data.len() >= 16 {
        let val1 = i64::from_le_bytes(data[0..8].try_into().unwrap());
        let val2 = i64::from_le_bytes(data[8..16].try_into().unwrap());

        // Test Money creation and checked arithmetic
        let m1 = Money::new(val1);
        let m2 = Money::new(val2);

        // Test checked addition and subtraction against overflow
        let _add = m1.add(m2);
        let _sub = m1.sub(m2);
        let _pos = m1.is_positive();
        let _zero = Money::zero();
    }
});
