//! Primary payment service — invoice lifecycle, payment execution, and ledger posting.

use std::sync::Arc;
use uuid::Uuid;

use crate::{
    domain::{
        invoice::{Invoice, InvoiceStatus},
        payment::Payment,
    },
    provider::{LightningProvider, ProviderError},
    repository::{
        invoice_repo::{InvoiceRepository, PaymentRepositoryError},
        payment_repo::PaymentRepository,
    },
};
use havenpay_ledger::{
    AccountId, EntryDirection, LedgerService, Money,
};

#[derive(Debug, thiserror::Error)]
pub enum PaymentServiceError {
    #[error("invoice not found")]
    NotFound,
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("provider error: {0}")]
    Provider(#[from] ProviderError),
    #[error("repository error: {0}")]
    Repository(#[from] PaymentRepositoryError),
    #[error("internal error: {0}")]
    Internal(#[from] anyhow::Error),
}

#[derive(Clone)]
pub struct PaymentService {
    provider: Arc<dyn LightningProvider>,
    invoices: Arc<dyn InvoiceRepository>,
    payments: Arc<dyn PaymentRepository>,
    ledger: Option<LedgerService>,
}

impl PaymentService {
    pub fn new(
        provider: Arc<dyn LightningProvider>,
        invoices: Arc<dyn InvoiceRepository>,
        payments: Arc<dyn PaymentRepository>,
    ) -> Self {
        Self {
            provider,
            invoices,
            payments,
            ledger: None,
        }
    }

    pub fn with_ledger(mut self, ledger: LedgerService) -> Self {
        self.ledger = Some(ledger);
        self
    }

    /// Create a new deposit Lightning invoice for a user.
    pub async fn create_deposit_invoice(
        &self,
        user_id: Uuid,
        amount_msat: u64,
        description: String,
        expiry_secs: u32,
    ) -> Result<Invoice, PaymentServiceError> {
        let res = self
            .provider
            .create_invoice(amount_msat, &description, expiry_secs)
            .await?;

        let invoice = Invoice::new(
            user_id,
            res.payment_hash,
            res.bolt11,
            amount_msat,
            description,
            res.expires_at,
        );

        self.invoices.create(&invoice).await?;
        tracing::info!(user_id = %user_id, payment_hash = %invoice.payment_hash, "deposit invoice created");

        Ok(invoice)
    }

    /// Lookup an invoice by payment hash.
    pub async fn get_invoice(&self, payment_hash: &str) -> Result<Invoice, PaymentServiceError> {
        Ok(self.invoices.find_by_hash(payment_hash).await?)
    }

    /// List invoices created for a user.
    pub async fn list_user_invoices(&self, user_id: Uuid) -> Result<Vec<Invoice>, PaymentServiceError> {
        Ok(self.invoices.list_for_user(user_id).await?)
    }

    /// List outbound payments made by a user.
    pub async fn list_user_payments(&self, user_id: Uuid) -> Result<Vec<Payment>, PaymentServiceError> {
        Ok(self.payments.list_for_user(user_id).await?)
    }

    /// Process settlement of an inbound invoice and post financial entry to ledger.
    pub async fn process_settlement(&self, payment_hash: &str) -> Result<(), PaymentServiceError> {
        if let Err(e) = self.invoices.mark_settled(payment_hash).await {
            match e {
                crate::repository::invoice_repo::PaymentRepositoryError::NotFound => {
                    // Invoice is already settled or not pending — skip posting ledger credit
                    return Ok(());
                }
                other => return Err(other.into()),
            }
        }
        tracing::info!(payment_hash = %payment_hash, "marked invoice settled");

        // If ledger service is configured, post double-entry transaction
        if let Some(ledger) = &self.ledger {
            // Find system accounts by code
            let accounts = ledger.list_accounts().await.map_err(|e| PaymentServiceError::Internal(e.into()))?;
            let liquidity_acc = accounts.iter().find(|a| a.code == "1000");
            let liability_acc = accounts.iter().find(|a| a.code == "2000");
            let fee_acc = accounts.iter().find(|a| a.code == "4000");

            if let (Some(liq), Some(liab), Some(fee)) = (liquidity_acc, liability_acc, fee_acc) {
                let amount_sats = (invoice.amount_msat / 1000) as i64;
                let fee_sats = (amount_sats * 1) / 100; // Transparent 1% platform fee
                let user_sats = amount_sats - fee_sats;

                let idempotency_key = Uuid::new_v5(&Uuid::NAMESPACE_OID, payment_hash.as_bytes());

                let lines = vec![
                    (liq.id, EntryDirection::Debit, Money::new(amount_sats)),
                    (liab.id, EntryDirection::Credit, Money::new(user_sats)),
                    (fee.id, EntryDirection::Credit, Money::new(fee_sats)),
                ];

                if let Err(e) = ledger.post_transaction(idempotency_key, format!("Settlement for invoice {payment_hash}"), lines).await {
                    tracing::error!(error = %e, payment_hash = %payment_hash, "failed to post settlement to ledger");
                } else {
                    tracing::info!(payment_hash = %payment_hash, amount_sats, fee_sats, "settlement ledger entry posted successfully");
                }
            }
        }

        Ok(())
    }

    /// Send an outbound Lightning payment.
    pub async fn send_payment(
        &self,
        user_id: Uuid,
        bolt11: String,
        amount_msat: u64,
        idempotency_key: Uuid,
    ) -> Result<Payment, PaymentServiceError> {
        // 1. Idempotency check
        if let Some(existing) = self.payments.find_by_idempotency_key(idempotency_key).await? {
            return Ok(existing);
        }

        // 2. Create pending payment record
        let payment_hash = format!("hash_{}", Uuid::new_v4());
        let payment = Payment::new(user_id, payment_hash, amount_msat, idempotency_key);
        
        if let Err(e) = self.payments.create(&payment).await {
            match e {
                havenpay_payments::repository::invoice_repo::PaymentRepositoryError::Conflict(_) => {
                    if let Some(existing) = self.payments.find_by_idempotency_key(idempotency_key).await? {
                        return Ok(existing);
                    }
                }
                other => return Err(other.into()),
            }
        }

        // 3. Execute via Lightning provider
        match self.provider.pay_invoice(&bolt11).await {
            Ok(res) => {
                self.payments
                    .mark_succeeded(payment.id, &res.preimage, res.fee_msat)
                    .await?;
                tracing::info!(user_id = %user_id, payment_id = %payment.id.0, "outbound payment succeeded");
                let mut updated = payment;
                updated.status = crate::domain::payment::PaymentStatus::Succeeded;
                updated.preimage = Some(res.preimage);
                updated.fee_msat = res.fee_msat;
                Ok(updated)
            }
            Err(e) => {
                let reason = e.to_string();
                self.payments.mark_failed(payment.id, &reason).await?;
                tracing::warn!(user_id = %user_id, payment_id = %payment.id.0, error = %reason, "outbound payment failed");
                Err(PaymentServiceError::Provider(e))
            }
        }
    }
}
