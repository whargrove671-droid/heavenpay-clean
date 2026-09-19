// Copyright (c) 2026 HavenPay Technologies Limited

//! LND REST API Provider Implementation.
//!
//! Connects to an LND node via its REST API (default port 8080).
//! Authenticates via Macaroon (`Grpc-Metadata-macaroon` HTTP header)
//! and handles base64-to-hex cryptographic decoding for hashes and preimages.

use std::time::Duration;
use async_trait::async_trait;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use reqwest::header::{HeaderMap, HeaderValue};
use serde::{Deserialize, Serialize};

use super::{CreateInvoiceResult, LightningProvider, NodeInfo, PayInvoiceResult, ProviderError};

/// Configuration for connecting to an LND node over REST.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LndConfig {
    pub rest_url: String,
    pub macaroon_hex: Option<String>,
    pub allow_insecure_tls: bool,
    pub timeout_secs: u64,
}

impl Default for LndConfig {
    fn default() -> Self {
        Self {
            rest_url: "https://127.0.0.1:8080".to_string(),
            macaroon_hex: None,
            allow_insecure_tls: true,
            timeout_secs: 30,
        }
    }
}

/// LND REST Lightning Provider.
pub struct LndRestProvider {
    client: reqwest::Client,
    base_url: String,
}

impl LndRestProvider {
    /// Create a new `LndRestProvider` with the given configuration.
    pub fn new(config: LndConfig) -> Result<Self, ProviderError> {
        let mut headers = HeaderMap::new();

        if let Some(ref mac) = config.macaroon_hex {
            let val = HeaderValue::from_str(mac)
                .map_err(|e| ProviderError::Connection(format!("invalid macaroon header: {e}")))?;
            headers.insert("Grpc-Metadata-macaroon", val);
        }

        let mut builder = reqwest::Client::builder()
            .default_headers(headers)
            .timeout(Duration::from_secs(config.timeout_secs));

        if config.allow_insecure_tls {
            builder = builder.danger_accept_invalid_certs(true);
        }

        let client = builder
            .build()
            .map_err(|e| ProviderError::Connection(format!("failed to initialize http client: {e}")))?;

        let base_url = config.rest_url.trim_end_matches('/').to_string();

        Ok(Self { client, base_url })
    }

    /// Internal helper: decode base64 or hex string to hex.
    fn decode_hash_to_hex(input: &str) -> Result<String, ProviderError> {
        // If it's already a 64-char hex string, return it
        if input.len() == 64 && input.chars().all(|c| c.is_ascii_hexdigit()) {
            return Ok(input.to_ascii_lowercase());
        }
        // Otherwise attempt base64 decoding
        let bytes = BASE64
            .decode(input)
            .map_err(|e| ProviderError::Internal(format!("invalid base64 hash from LND: {e}")))?;
        Ok(hex::encode(bytes))
    }
}

// ---------------------------------------------------------------------------
// LND REST Payload Models
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct LndAddInvoiceRequest<'a> {
    value_msat: u64,
    memo: &'a str,
    expiry: u32,
}

#[derive(Deserialize)]
struct LndAddInvoiceResponse {
    r_hash: String,
    payment_request: String,
}

#[derive(Serialize)]
struct LndSendPaymentRequest<'a> {
    payment_request: &'a str,
    timeout_seconds: u32,
}

#[derive(Deserialize)]
struct LndRouteHop {
    #[serde(default)]
    total_fees_msat: Option<String>,
}

#[derive(Deserialize)]
struct LndSendPaymentResponse {
    #[serde(default)]
    payment_error: String,
    #[serde(default)]
    payment_preimage: String,
    #[serde(default)]
    payment_hash: String,
    #[serde(default)]
    payment_route: Option<LndRouteHop>,
}

#[derive(Deserialize)]
struct LndGetInfoResponse {
    identity_pubkey: String,
    alias: String,
    num_active_channels: u32,
    block_height: u32,
}

#[async_trait]
impl LightningProvider for LndRestProvider {
    async fn create_invoice(
        &self,
        amount_msat: u64,
        description: &str,
        expiry_secs: u32,
    ) -> Result<CreateInvoiceResult, ProviderError> {
        let url = format!("{}/v1/invoices", self.base_url);
        let req_body = LndAddInvoiceRequest {
            value_msat: amount_msat,
            memo: description,
            expiry: expiry_secs,
        };

        let resp = self
            .client
            .post(&url)
            .json(&req_body)
            .send()
            .await
            .map_err(|e| ProviderError::Connection(e.to_string()))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(ProviderError::Internal(format!(
                "LND /v1/invoices failed ({status}): {text}"
            )));
        }

        let data: LndAddInvoiceResponse = resp
            .json()
            .await
            .map_err(|e| ProviderError::Internal(format!("failed to parse LND invoice response: {e}")))?;

        let payment_hash = Self::decode_hash_to_hex(&data.r_hash)?;
        let expires_at = chrono::Utc::now() + chrono::Duration::seconds(expiry_secs as i64);

        Ok(CreateInvoiceResult {
            payment_hash,
            bolt11: data.payment_request,
            expires_at,
        })
    }

    async fn pay_invoice(&self, bolt11: &str) -> Result<PayInvoiceResult, ProviderError> {
        let url = format!("{}/v1/channels/transactions", self.base_url);
        let req_body = LndSendPaymentRequest {
            payment_request: bolt11,
            timeout_seconds: 60,
        };

        let resp = self
            .client
            .post(&url)
            .json(&req_body)
            .send()
            .await
            .map_err(|e| ProviderError::Connection(e.to_string()))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(ProviderError::PaymentFailed(format!(
                "LND payment request rejected ({status}): {text}"
            )));
        }

        let data: LndSendPaymentResponse = resp
            .json()
            .await
            .map_err(|e| ProviderError::Internal(format!("failed to parse LND payment response: {e}")))?;

        if !data.payment_error.is_empty() {
            return Err(ProviderError::PaymentFailed(data.payment_error));
        }

        let payment_hash = Self::decode_hash_to_hex(&data.payment_hash)?;
        let preimage = Self::decode_hash_to_hex(&data.payment_preimage)?;

        let fee_msat = data
            .payment_route
            .and_then(|r| r.total_fees_msat)
            .and_then(|f| f.parse::<u64>().ok())
            .unwrap_or(0);

        Ok(PayInvoiceResult {
            payment_hash,
            preimage,
            fee_msat,
        })
    }

    async fn get_node_info(&self) -> Result<NodeInfo, ProviderError> {
        let url = format!("{}/v1/getinfo", self.base_url);
        let resp = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| ProviderError::Connection(e.to_string()))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(ProviderError::Internal(format!(
                "LND /v1/getinfo failed ({status}): {text}"
            )));
        }

        let data: LndGetInfoResponse = resp
            .json()
            .await
            .map_err(|e| ProviderError::Internal(format!("failed to parse LND getinfo response: {e}")))?;

        Ok(NodeInfo {
            node_id: data.identity_pubkey,
            alias: data.alias,
            num_channels: data.num_active_channels,
            block_height: data.block_height,
        })
    }
}
