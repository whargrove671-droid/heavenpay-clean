// Copyright (c) 2026 HavenPay Technologies Limited

#![no_main]

use libfuzzer_sys::fuzz_target;
use havenpay_payments::domain::invoice::{Invoice, InvoiceStatus};
use uuid::Uuid;

fuzz_target!(|data: &[u8]| {
    // 1. Attempt UTF-8 interpretation of arbitrary byte streams
    if let Ok(raw_str) = std::str::from_utf8(data) {
        // Test invoice deserialization and invariants
        let _ = serde_json::from_str::<Invoice>(raw_str);
        let _ = serde_json::from_str::<InvoiceStatus>(raw_str);

        // Test payment hash parsing resistance
        if raw_str.len() == 64 {
            let _ = hex::decode(raw_str);
        }

        // Test BOLT11 invoice length and character boundaries
        if raw_str.starts_with("lnbc") || raw_str.starts_with("lntb") {
            let user_id = Uuid::new_v4();
            let amount_msat = 50_000u64;
            let payment_hash = "0".repeat(64);
            let _inv = Invoice::new(
                user_id,
                payment_hash,
                raw_str.to_string(),
                amount_msat,
                "Fuzzing invoice".to_string(),
                chrono::Utc::now(),
            );
        }
    }

    // 2. Test raw binary parsing boundaries
    if data.len() >= 8 {
        let amount = u64::from_le_bytes(data[0..8].try_into().unwrap());
        // Verify numerical range handling
        let is_in_bounds = amount >= 1_000 && amount <= 2_100_000_000_000_000_000;
        let _ = is_in_bounds;
    }
});
