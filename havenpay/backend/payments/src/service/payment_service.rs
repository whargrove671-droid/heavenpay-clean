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
use havenpay_ledger::{EntryDirection, LedgerService, Money};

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
    pub async fn list_user_invoices(
        &self,
        user_id: Uuid,
    ) -> Result<Vec<Invoice>, PaymentServiceError> {
        Ok(self.invoices.list_for_user(user_id).await?)
    }

    /// List outbound payments made by a user.
    pub async fn list_user_payments(
        &self,
        user_id: Uuid,
    ) -> Result<Vec<Payment>, PaymentServiceError> {
        Ok(self.payments.list_for_user(user_id).await?)
    }

    /// Process settlement of an inbound invoice and post financial entry to ledger.
    ///
    /// Settlement order: ledger entry is posted first, then the invoice is marked
    /// settled.  This ensures that a ledger failure leaves the invoice retryable
    /// (still pending) instead of silently swallowing the credit.
    pub async fn process_settlement(&self, payment_hash: &str) -> Result<(), PaymentServiceError> {
        // Look up the invoice — it must exist and be pending.
        let invoice = match self.invoices.find_by_hash(payment_hash).await {
            Ok(inv) if inv.status == InvoiceStatus::Pending => inv,
            Ok(_) => {
                // Already settled or in a terminal state — skip.
                return Ok(());
            }
            Err(crate::repository::invoice_repo::PaymentRepositoryError::NotFound) => {
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        };

        // Post ledger entry FIRST (before marking settled).
        if let Some(ledger) = &self.ledger {
            let accounts = ledger
                .list_accounts()
                .await
                .map_err(|e| PaymentServiceError::Internal(e.into()))?;
            let liquidity_acc = accounts.iter().find(|a| a.code == "1000");
            let user_code = format!("2000-{}", invoice.user_id);
            let liability_acc = accounts
                .iter()
                .find(|a| a.code == user_code)
                .or_else(|| accounts.iter().find(|a| a.code == "2000"));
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

                // This is idempotent — safe to retry.
                if let Err(e) = ledger
                    .post_transaction(
                        idempotency_key,
                        format!("Settlement for invoice {payment_hash}"),
                        lines,
                    )
                    .await
                {
                    tracing::error!(error = %e, payment_hash = %payment_hash, "failed to post settlement to ledger — invoice stays pending for retry");
                    return Err(PaymentServiceError::Internal(e.into()));
                }
                tracing::info!(payment_hash = %payment_hash, amount_sats, fee_sats, "settlement ledger entry posted successfully");
            }
        }

        // Ledger succeeded (or no ledger configured) — now mark settled.
        match self.invoices.mark_settled(payment_hash).await {
            Ok(_) => {
                tracing::info!(payment_hash = %payment_hash, "marked invoice settled");
            }
            Err(crate::repository::invoice_repo::PaymentRepositoryError::NotFound) => {
                // Race: another worker already settled it.  Ledger entry was
                // idempotent so no double-credit.
            }
            Err(e) => return Err(e.into()),
        };

        Ok(())
    }

    /// Send an outbound Lightning payment.
    ///
    /// Flow: reserve funds (ledger debit) → execute Lightning → on failure, reverse.
    /// The reserve-before-pay pattern eliminates the TOCTOU race where concurrent
    /// requests could overdraft between a balance check and a debit.
    pub async fn send_payment(
        &self,
        user_id: Uuid,
        bolt11: String,
        amount_msat: u64,
        idempotency_key: Uuid,
    ) -> Result<Payment, PaymentServiceError> {
        // 1. Idempotency check
        let existing_opt = self
            .payments
            .find_by_idempotency_key(idempotency_key)
            .await?;

        if let Some(ref existing) = existing_opt {
            if existing.status != crate::domain::payment::PaymentStatus::Pending {
                return Ok(existing.clone());
            }
        }

        let req_sats = (amount_msat / 1000) as i64;

        // 2. Reserve funds — post ledger debit BEFORE Lightning call (only if not already created)
        let reservation = if existing_opt.is_none() {
            if let Some(ledger) = &self.ledger {
                let accounts = ledger
                    .list_accounts()
                    .await
                    .map_err(|e| PaymentServiceError::Internal(e.into()))?;
                let user_code = format!("2000-{}", user_id);
                let liab_acc = accounts
                    .iter()
                    .find(|a| a.code == user_code)
                    .ok_or_else(|| PaymentServiceError::Conflict(format!(
                        "no liability account found for user {user_id}; create account {user_code} first",
                    )))?;
                let liq_acc = accounts.iter().find(|a| a.code == "1000").ok_or_else(|| {
                    PaymentServiceError::Internal(anyhow::anyhow!("liquidity account 1000 not found"))
                })?;

                let reserve_idem = Uuid::new_v5(&idempotency_key, b"outbound_reserve");
                let lines = vec![
                    (liab_acc.id, EntryDirection::Debit, Money::new(req_sats)),
                    (liq_acc.id, EntryDirection::Credit, Money::new(req_sats)),
                ];
                ledger
                    .post_transaction_with_balance_check(
                        reserve_idem,
                        format!("Reserve for outbound payment {}", idempotency_key),
                        lines,
                        liab_acc.id,
                        req_sats,
                    )
                    .await
                    .map_err(|e| match e {
                        havenpay_ledger::LedgerError::Repository(
                            havenpay_ledger::repository::account_repo::LedgerRepositoryError::Conflict(msg),
                        ) => PaymentServiceError::Conflict(msg),
                        other => PaymentServiceError::Internal(other.into()),
                    })?;

                Some((liab_acc.id, liq_acc.id))
            } else {
                None
            }
        } else {
            None
        };

        // 3. Create pending payment record if not existing.
        let payment = if let Some(existing) = existing_opt {
            existing
        } else {
            let payment_hash = format!("hash_{}", Uuid::new_v4());
            let p = Payment::new(user_id, payment_hash, amount_msat, idempotency_key);
            if let Err(e) = self.payments.create(&p).await {
                match e {
                    PaymentRepositoryError::Conflict(_) => {
                        if let Some(ex) = self.payments.find_by_idempotency_key(idempotency_key).await? {
                            ex
                        } else {
                            return Err(e.into());
                        }
                    }
                    other => return Err(other.into()),
                }
            } else {
                p
            }
        };

        // 4. Execute via Lightning provider.
        match self.provider.pay_invoice(&bolt11).await {
            Ok(res) => {
                self.payments
                    .mark_succeeded(payment.id, &res.preimage, res.fee_msat)
                    .await?;
                tracing::info!(user_id = %user_id, payment_id = %payment.id.0, "outbound payment succeeded");

                // Post any Lightning routing fee as an additional ledger entry.
                let fee_sats = (res.fee_msat / 1000) as i64;
                if fee_sats > 0 {
                    if let (Some(ledger), Some((liab_id, _))) = (&self.ledger, reservation) {
                        if let Ok(accounts) = ledger.list_accounts().await {
                            let fee_acc = accounts.iter().find(|a| a.code == "4000");
                            if let Some(fee) = fee_acc {
                                let fee_idem = Uuid::new_v5(&idempotency_key, b"outbound_fee");
                                let fee_lines = vec![
                                    (liab_id, EntryDirection::Debit, Money::new(fee_sats)),
                                    (fee.id, EntryDirection::Credit, Money::new(fee_sats)),
                                ];
                                if let Err(e) = ledger
                                    .post_transaction(
                                        fee_idem,
                                        format!("Routing fee for payment {}", payment.id.0),
                                        fee_lines,
                                    )
                                    .await
                                {
                                    tracing::error!(error = %e, payment_id = %payment.id.0, "failed to post routing fee ledger entry");
                                }
                            }
                        }
                    }
                }

                let mut updated = payment;
                updated.status = crate::domain::payment::PaymentStatus::Succeeded;
                updated.preimage = Some(res.preimage);
                updated.fee_msat = res.fee_msat;
                Ok(updated)
            }
            Err(e) => {
                let reason = e.to_string();
                let is_ambiguous = matches!(e, ProviderError::Connection(_));
                if is_ambiguous {
                    tracing::warn!(
                        user_id = %user_id,
                        payment_id = %payment.id.0,
                        error = %reason,
                        "ambiguous provider error — payment remains pending; ledger reservation NOT reversed"
                    );
                } else {
                    self.payments.mark_failed(payment.id, &reason).await?;
                    tracing::warn!(user_id = %user_id, payment_id = %payment.id.0, error = %reason, "outbound payment failed");

                    // Reverse the ledger reservation — idempotent reversal entry.
                    if let (Some(ledger), Some((liab_id, liq_id))) = (&self.ledger, reservation) {
                        let reversal_idem = Uuid::new_v5(&idempotency_key, b"outbound_reversal");
                        let reversal_lines = vec![
                            (liq_id, EntryDirection::Debit, Money::new(req_sats)),
                            (liab_id, EntryDirection::Credit, Money::new(req_sats)),
                        ];
                        if let Err(rev_err) = ledger
                            .post_transaction(
                                reversal_idem,
                                format!("Reversal for failed payment {}", payment.id.0),
                                reversal_lines,
                            )
                            .await
                        {
                            tracing::error!(
                                error = %rev_err,
                                payment_id = %payment.id.0,
                                "CRITICAL: failed to reverse ledger reservation — manual intervention required"
                            );
                        }
                    }
                }

                Err(PaymentServiceError::Provider(e))
            }
        }
    }
}
