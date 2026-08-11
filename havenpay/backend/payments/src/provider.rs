// Copyright (c) 2026 HavenPay Technologies Limited

//! Lightning provider trait abstraction and Mock implementation.

use async_trait::async_trait;
use rand::TryRng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("invoice expired")]
    InvoiceExpired,
    #[error("payment failed: {0}")]
    PaymentFailed(String),
    #[error("provider connection error: {0}")]
    Connection(String),
    #[error("internal error: {0}")]
    Internal(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateInvoiceResult {
    pub payment_hash: String,
    pub bolt11: String,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayInvoiceResult {
    pub payment_hash: String,
    pub preimage: String,
    pub fee_msat: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeInfo {
    pub node_id: String,
    pub alias: String,
    pub num_channels: u32,
    pub block_height: u32,
}

/// Port: Abstract Lightning Network node interface.
#[async_trait]
pub trait LightningProvider: Send + Sync {
    async fn create_invoice(
        &self,
        amount_msat: u64,
        description: &str,
        expiry_secs: u32,
    ) -> Result<CreateInvoiceResult, ProviderError>;

    async fn pay_invoice(&self, bolt11: &str) -> Result<PayInvoiceResult, ProviderError>;

    async fn get_node_info(&self) -> Result<NodeInfo, ProviderError>;
}

/// Mock implementation of `LightningProvider` for local dev & automated testing.
#[derive(Clone, Default)]
pub struct MockLightningProvider;

impl MockLightningProvider {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl LightningProvider for MockLightningProvider {
    async fn create_invoice(
        &self,
        amount_msat: u64,
        description: &str,
        expiry_secs: u32,
    ) -> Result<CreateInvoiceResult, ProviderError> {
        let mut preimage_bytes = [0u8; 32];
        rand::rng()
            .try_fill_bytes(&mut preimage_bytes)
            .map_err(|error| ProviderError::Internal(error.to_string()))?;

        let mut hasher = Sha256::new();
        hasher.update(preimage_bytes);
        let payment_hash = hex::encode(hasher.finalize());

        let fake_bolt11 = format!("lnbc{}1p{}", amount_msat / 1000, &payment_hash[0..16]);
        let expires_at = chrono::Utc::now() + chrono::Duration::seconds(expiry_secs as i64);

        tracing::info!(amount_msat, description, payment_hash = %payment_hash, "mock invoice created");

        Ok(CreateInvoiceResult {
            payment_hash,
            bolt11: fake_bolt11,
            expires_at,
        })
    }

    async fn pay_invoice(&self, bolt11: &str) -> Result<PayInvoiceResult, ProviderError> {
        let mut preimage_bytes = [0u8; 32];
        rand::rng()
            .try_fill_bytes(&mut preimage_bytes)
            .map_err(|error| ProviderError::Internal(error.to_string()))?;
        let preimage = hex::encode(preimage_bytes);

        let mut hasher = Sha256::new();
        hasher.update(preimage_bytes);
        let payment_hash = hex::encode(hasher.finalize());

        tracing::info!(bolt11, payment_hash = %payment_hash, "mock payment sent successfully");

        Ok(PayInvoiceResult {
            payment_hash,
            preimage,
            fee_msat: 1000, // 1 sat routing fee
        })
    }

    async fn get_node_info(&self) -> Result<NodeInfo, ProviderError> {
        Ok(NodeInfo {
            node_id: "020000000000000000000000000000000000000000000000000000000000000000"
                .to_string(),
            alias: "HavenPay-MockNode".to_string(),
            num_channels: 10,
            block_height: 850000,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_provider_error_display() {
        assert_eq!(
            format!("{}", ProviderError::InvoiceExpired),
            "invoice expired"
        );
        assert_eq!(
            format!("{}", ProviderError::PaymentFailed("no route".into())),
            "payment failed: no route"
        );
        assert_eq!(
            format!("{}", ProviderError::Connection("timeout".into())),
            "provider connection error: timeout"
        );
        assert_eq!(
            format!("{}", ProviderError::Internal("out of memory".into())),
            "internal error: out of memory"
        );
    }

    #[tokio::test]
    async fn test_mock_lightning_provider_operations() {
        let provider = MockLightningProvider::new();

        // Node info
        let info = provider.get_node_info().await.unwrap();
        assert_eq!(info.alias, "HavenPay-MockNode");
        assert_eq!(info.num_channels, 10);

        // Create invoice
        let created = provider
            .create_invoice(50_000, "Coffee", 3600)
            .await
            .unwrap();
        assert_eq!(created.payment_hash.len(), 64);
        assert!(created.bolt11.starts_with("lnbc501p"));

        // Pay invoice
        let paid = provider.pay_invoice(&created.bolt11).await.unwrap();
        assert_eq!(paid.payment_hash.len(), 64);
        assert_eq!(paid.preimage.len(), 64);
        assert_eq!(paid.fee_msat, 1000);
    }
}
