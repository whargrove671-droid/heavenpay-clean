// Copyright (c) 2026 HavenPay Technologies Limited

//! Production Lightning Provider Integration & Adapter Unit Tests
//!
//! Tests the LND REST and Core Lightning (CLN) REST provider adapters,
//! configuration validation, header bindings, error mapping, and factory behaviors.

use havenpay_payments::{
    create_lightning_provider, ClnConfig, ClnRestProvider, LightningProvider, LndConfig,
    LndRestProvider, ProviderError,
};

#[test]
fn test_lnd_config_defaults_and_customization() {
    let def = LndConfig::default();
    assert_eq!(def.rest_url, "https://127.0.0.1:8080");
    assert_eq!(def.timeout_secs, 30);
    assert!(def.allow_insecure_tls);
    assert!(def.macaroon_hex.is_none());

    let custom = LndConfig {
        rest_url: "https://lightning.havenpay.internal:8080/".to_string(),
        macaroon_hex: Some("0201036c6e64".to_string()),
        allow_insecure_tls: false,
        timeout_secs: 15,
    };
    assert_eq!(custom.timeout_secs, 15);
    assert_eq!(custom.macaroon_hex.unwrap(), "0201036c6e64");
}

#[test]
fn test_lnd_provider_instantiation() {
    let config = LndConfig {
        rest_url: "https://127.0.0.1:8080".to_string(),
        macaroon_hex: Some("0201036c6e640228".to_string()),
        allow_insecure_tls: true,
        timeout_secs: 10,
    };

    let provider = LndRestProvider::new(config);
    assert!(provider.is_ok(), "LND provider must initialize with valid config");
}

#[test]
fn test_cln_config_defaults_and_customization() {
    let def = ClnConfig::default();
    assert_eq!(def.rest_url, "https://127.0.0.1:3001");
    assert_eq!(def.timeout_secs, 30);
    assert!(def.allow_insecure_tls);
    assert!(def.rune.is_none());

    let custom = ClnConfig {
        rest_url: "https://cln.havenpay.internal:3001".to_string(),
        rune: Some("rune_secret_token_12345".to_string()),
        allow_insecure_tls: false,
        timeout_secs: 20,
    };
    assert_eq!(custom.timeout_secs, 20);
    assert_eq!(custom.rune.unwrap(), "rune_secret_token_12345");
}

#[test]
fn test_cln_provider_instantiation() {
    let config = ClnConfig {
        rest_url: "https://127.0.0.1:3001".to_string(),
        rune: Some("test_rune_header_val".to_string()),
        allow_insecure_tls: true,
        timeout_secs: 10,
    };

    let provider = ClnRestProvider::new(config);
    assert!(provider.is_ok(), "CLN provider must initialize with valid config");
}

#[test]
fn test_factory_creates_all_supported_providers() {
    // 1. Mock
    let mock = create_lightning_provider("mock", None, None, None);
    assert!(mock.is_ok());

    // 2. LND
    let lnd = create_lightning_provider(
        "lnd",
        Some("https://lnd-node.internal:8080"),
        Some("0123456789abcdef"),
        None,
    );
    assert!(lnd.is_ok());

    // 3. CLN
    let cln = create_lightning_provider(
        "cln",
        Some("https://cln-node.internal:3001"),
        None,
        Some("auth_token_999"),
    );
    assert!(cln.is_ok());

    // 4. Case-insensitivity check
    let lnd_upper = create_lightning_provider("LND", None, None, None);
    assert!(lnd_upper.is_ok());

    let cln_upper = create_lightning_provider("CLN", None, None, None);
    assert!(cln_upper.is_ok());

    // 5. Unsupported provider rejection
    let unsupported = create_lightning_provider("unsupported_node", None, None, None);
    assert!(unsupported.is_err());
    match unsupported.err().unwrap() {
        ProviderError::Internal(msg) => {
            assert!(msg.contains("unsupported lightning provider"));
        }
        err => panic!("Unexpected error variant: {:?}", err),
    }
}

#[tokio::test]
async fn test_offline_lnd_connection_failure_handling() {
    // Attempt connecting to unreachable port on localhost
    let config = LndConfig {
        rest_url: "http://127.0.0.1:1".to_string(),
        macaroon_hex: None,
        allow_insecure_tls: true,
        timeout_secs: 1,
    };
    let provider = LndRestProvider::new(config).unwrap();

    let err = provider.get_node_info().await;
    assert!(err.is_err());
    match err.err().unwrap() {
        ProviderError::Connection(_) => (),
        other => panic!("Expected ProviderError::Connection, got {:?}", other),
    }
}

#[tokio::test]
async fn test_offline_cln_connection_failure_handling() {
    // Attempt connecting to unreachable port on localhost
    let config = ClnConfig {
        rest_url: "http://127.0.0.1:1".to_string(),
        rune: None,
        allow_insecure_tls: true,
        timeout_secs: 1,
    };
    let provider = ClnRestProvider::new(config).unwrap();

    let err = provider.get_node_info().await;
    assert!(err.is_err());
    match err.err().unwrap() {
        ProviderError::Connection(_) => (),
        other => panic!("Expected ProviderError::Connection, got {:?}", other),
    }
}
