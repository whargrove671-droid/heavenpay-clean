// Copyright (c) 2026 HavenPay Technologies Limited

#![no_main]

use libfuzzer_sys::fuzz_target;
use havenpay_identity::domain::device::Device;
use uuid::Uuid;

fuzz_target!(|data: &[u8]| {
    // 1. Test base64url credential ID decoding against arbitrary byte sequences
    if let Ok(raw_str) = std::str::from_utf8(data) {
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        use base64::Engine;
        let _ = URL_SAFE_NO_PAD.decode(raw_str);

        // Test JSON credential payload parsing
        let _ = serde_json::from_str::<serde_json::Value>(raw_str);
    }

    // 2. Test Device registration model with fuzzed byte inputs
    if data.len() >= 16 {
        let user_id = Uuid::new_v4();
        let cred_id = hex::encode(&data[0..16.min(data.len())]);
        let pub_key = hex::encode(data);
        let _dev = Device::new(
            user_id,
            "Fuzz Device".to_string(),
            cred_id,
            pub_key,
            "secp256r1".to_string(),
            0,
        );
    }
});
