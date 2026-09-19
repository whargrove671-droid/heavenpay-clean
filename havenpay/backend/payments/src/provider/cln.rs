// Copyright (c) 2026 HavenPay Technologies Limited

//! Core Lightning (CLN) REST API Provider Implementation.
//!
//! Connects to a Core Lightning node via its REST plugin (clnrest or c-lightning-REST).
//! Authenticates using Runes or client API tokens.

use std::time::Duration;
use async_trait::async_trait;
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION};
use serde::{Deserialize, Serialize};

use super::{CreateInvoiceResult, LightningProvider, NodeInfo, PayInvoiceResult, ProviderError};

/// Configuration for connecting to a Core Lightning (CLN) node over REST.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClnConfig {
    pub rest_url: String,
    pub rune: Option<String>,
    pub allow_insecure_tls: bool,
    pub timeout_secs: u64,
}

impl Default for ClnConfig {
    fn default() -> Self {
        Self {
            rest_url: "https://127.0.0.1:3001".to_string(),
            rune: None,
            allow_insecure_tls: true,
            timeout_secs: 30,
        }
    }
}

/// Core Lightning REST Provider.
pub struct ClnRestProvider {
    client: reqwest::Client,
    base_url: String,
}

impl ClnRestProvider {
    /// Create a new `ClnRestProvider` with the given configuration.
    pub fn new(config: ClnConfig) -> Result<Self, ProviderError> {
        let mut headers = HeaderMap::new();

        if let Some(ref rune) = config.rune {
            // CLN REST plugins accept rune in "rune" header or Authorization bearer
            if let Ok(val) = HeaderValue::from_str(rune) {
                headers.insert("rune", val.clone());
            }
            if let Ok(bearer_val) = HeaderValue::from_str(&format!("Bearer {rune}")) {
                headers.insert(AUTHORIZATION, bearer_val);
            }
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
}

// ---------------------------------------------------------------------------
// CLN REST Payload Models
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct ClnInvoiceRequest<'a> {
    amount_msat: u64,
    label: String,
    description: &'a str,
    expiry: u32,
}

#[derive(Deserialize)]
struct ClnInvoiceResponse {
    payment_hash: String,
    bolt11: String,
    #[serde(default)]
    expires_at: Option<i64>,
}

#[derive(Serialize)]
struct ClnPayRequest<'a> {
    bolt11: &'a str,
}

#[derive(Deserialize)]
struct ClnPayResponse {
    #[serde(default)]
    payment_preimage: String,
    #[serde(default)]
    payment_hash: String,
    #[serde(default)]
    amount_msat: Option<u64>,
    #[serde(default)]
    amount_sent_msat: Option<u64>,
    #[serde(default)]
    status: Option<String>,
}

#[derive(Deserialize)]
struct ClnGetInfoResponse {
    id: String,
    alias: String,
    #[serde(default)]
    num_active_channels: Option<u32>,
    #[serde(default)]
    num_channels: Option<u32>,
    #[serde(default)]
    blockheight: u32,
}

#[async_trait]
impl LightningProvider for ClnRestProvider {
    async fn create_invoice(
        &self,
        amount_msat: u64,
        description: &str,
        expiry_secs: u32,
    ) -> Result<CreateInvoiceResult, ProviderError> {
        let url = format!("{}/v1/invoice", self.base_url);
        let label = format!("inv_{}_{}", chrono::Utc::now().timestamp_millis(), uuid::Uuid::new_v4().simple());

        let req_body = ClnInvoiceRequest {
            amount_msat,
            label,
            description,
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
                "CLN /v1/invoice failed ({status}): {text}"
            )));
        }

        let data: ClnInvoiceResponse = resp
            .json()
            .await
            .map_err(|e| ProviderError::Internal(format!("failed to parse CLN invoice response: {e}")))?;

        let expires_at = data
            .expires_at
            .and_then(|ts| chrono::DateTime::from_timestamp(ts, 0))
            .unwrap_or_else(|| chrono::Utc::now() + chrono::Duration::seconds(expiry_secs as i64));

        Ok(CreateInvoiceResult {
            payment_hash: data.payment_hash,
            bolt11: data.bolt11,
            expires_at,
        })
    }

    async fn pay_invoice(&self, bolt11: &str) -> Result<PayInvoiceResult, ProviderError> {
        let url = format!("{}/v1/pay", self.base_url);
        let req_body = ClnPayRequest { bolt11 };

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
                "CLN /v1/pay rejected ({status}): {text}"
            )));
        }

        let data: ClnPayResponse = resp
            .json()
            .await
            .map_err(|e| ProviderError::Internal(format!("failed to parse CLN pay response: {e}")))?;

        if let Some(ref status) = data.status {
            if status != "complete" && status != "pending" {
                return Err(ProviderError::PaymentFailed(format!("payment status is {status}")));
            }
        }

        let fee_msat = match (data.amount_sent_msat, data.amount_msat) {
            (Some(sent), Some(amt)) => sent.saturating_sub(amt),
            _ => 0,
        };

        Ok(PayInvoiceResult {
            payment_hash: data.payment_hash,
            preimage: data.payment_preimage,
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
                "CLN /v1/getinfo failed ({status}): {text}"
            )));
        }

        let data: ClnGetInfoResponse = resp
            .json()
            .await
            .map_err(|e| ProviderError::Internal(format!("failed to parse CLN getinfo response: {e}")))?;

        let num_channels = data
            .num_active_channels
            .or(data.num_channels)
            .unwrap_or(0);

        Ok(NodeInfo {
            node_id: data.id,
            alias: data.alias,
            num_channels,
            block_height: data.blockheight,
        })
    }
}
