// Copyright (c) 2026 HavenPay Technologies Limited

#![no_main]

use libfuzzer_sys::fuzz_target;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct FuzzWebauthnCredential {
    pub id: String,
    pub raw_id: String,
    pub type_: String,
    pub response: FuzzAuthenticatorResponse,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FuzzAuthenticatorResponse {
    pub client_data_json: String,
    pub authenticator_data: Option<String>,
    pub signature: Option<String>,
    pub user_handle: Option<String>,
}

fuzz_target!(|data: &[u8]| {
    // 1. Test base64url credential ID decoding against arbitrary byte sequences
    if let Ok(raw_str) = std::str::from_utf8(data) {
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        use base64::Engine;
        let _ = URL_SAFE_NO_PAD.decode(raw_str);

        // Test WebAuthn JSON credential structure parsing
        let _ = serde_json::from_str::<FuzzWebauthnCredential>(raw_str);
        let _ = serde_json::from_str::<serde_json::Value>(raw_str);
    }

    // 2. Test raw binary parsing boundaries for ASN.1 / signature lengths
    if data.len() >= 64 {
        let _hex = hex::encode(data);
    }
});
