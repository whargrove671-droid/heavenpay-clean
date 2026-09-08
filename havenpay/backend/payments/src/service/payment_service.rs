// Copyright (c) 2026 HavenPay Technologies Limited

//! Primary payment service — invoice lifecycle, payment execution, and ledger posting.

use std::sync::Arc;
use uuid::Uuid;

use crate::{
    domain::{
        invoice::{Invoice, InvoiceStatus},
        payment::Payment,
    },
    provider::{LightningProvider, NodeInfo, ProviderError},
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
        if amount_msat < 1000 {
            return Err(PaymentServiceError::Conflict(
                "deposit invoice amount must be at least 1,000 msat (1 satoshi)".to_string(),
            ));
        }
        if amount_msat > 2_100_000_000_000_000_000 {
            return Err(PaymentServiceError::Conflict(
                "deposit invoice amount exceeds maximum monetary limit".to_string(),
            ));
        }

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

    /// Retrieve underlying Lightning Network node information and connectivity health.
    pub async fn get_node_info(&self) -> Result<NodeInfo, PaymentServiceError> {
        Ok(self.provider.get_node_info().await?)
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
            let liquidity_acc = accounts.iter().find(|a| a.code == "1000").ok_or_else(|| {
                PaymentServiceError::Internal(anyhow::anyhow!("liquidity account 1000 not found"))
            })?;
            // Get or atomically create isolated user liability account (2000-{user_id})
            let liability_acc = ledger
                .get_or_create_user_account(invoice.user_id)
                .await
                .map_err(|e| PaymentServiceError::Internal(e.into()))?;
            let fee_acc = accounts.iter().find(|a| a.code == "4000").ok_or_else(|| {
                PaymentServiceError::Internal(anyhow::anyhow!("fee revenue account 4000 not found"))
            })?;

            let amount_sats = (invoice.amount_msat / 1000) as i64;
            if amount_sats > 0 {
                let fee_sats = amount_sats / 100; // Transparent 1% platform fee
                let user_sats = amount_sats - fee_sats;

                let idempotency_key = Uuid::new_v5(&Uuid::NAMESPACE_OID, payment_hash.as_bytes());

                // SEC-CRIT-01: When fee_sats == 0 (<100 sat micropayments), avoid zero-amount lines
                // which violate ledger positive-amount invariants and DB check constraints.
                let lines = if fee_sats > 0 {
                    vec![
                        (
                            liquidity_acc.id,
                            EntryDirection::Debit,
                            Money::new(amount_sats),
                        ),
                        (
                            liability_acc.id,
                            EntryDirection::Credit,
                            Money::new(user_sats),
                        ),
                        (fee_acc.id, EntryDirection::Credit, Money::new(fee_sats)),
                    ]
                } else {
                    vec![
                        (
                            liquidity_acc.id,
                            EntryDirection::Debit,
                            Money::new(amount_sats),
                        ),
                        (
                            liability_acc.id,
                            EntryDirection::Credit,
                            Money::new(amount_sats),
                        ),
                    ]
                };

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
        if amount_msat < 1000 {
            return Err(PaymentServiceError::Conflict(
                "payment amount must be at least 1,000 msat (1 satoshi)".to_string(),
            ));
        }
        if amount_msat > 2_100_000_000_000_000_000 {
            return Err(PaymentServiceError::Conflict(
                "payment amount exceeds maximum monetary limit".to_string(),
            ));
        }

        // 1. Idempotency check
        let existing_opt = self
            .payments
            .find_by_idempotency_key(idempotency_key)
            .await?;

        if let Some(ref existing) = existing_opt {
            if existing.user_id != user_id {
                return Err(PaymentServiceError::Conflict(format!(
                    "idempotency key {} belongs to a different user",
                    idempotency_key
                )));
            }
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
                    PaymentServiceError::Internal(anyhow::anyhow!(
                        "liquidity account 1000 not found"
                    ))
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
                        if let Some(ex) = self
                            .payments
                            .find_by_idempotency_key(idempotency_key)
                            .await?
                        {
                            if ex.user_id != user_id {
                                return Err(PaymentServiceError::Conflict(format!(
                                    "idempotency key {} belongs to a different user",
                                    idempotency_key
                                )));
                            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::payment::{PaymentId, PaymentStatus};
    use crate::provider::MockLightningProvider;
    use async_trait::async_trait;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Default)]
    struct MockInvoiceRepository {
        invoices: Mutex<HashMap<String, Invoice>>,
    }

    #[async_trait]
    impl InvoiceRepository for MockInvoiceRepository {
        async fn create(&self, invoice: &Invoice) -> Result<(), PaymentRepositoryError> {
            let mut store = self.invoices.lock().unwrap();
            if store.contains_key(&invoice.payment_hash) {
                return Err(PaymentRepositoryError::Conflict(
                    "invoice hash exists".to_string(),
                ));
            }
            store.insert(invoice.payment_hash.clone(), invoice.clone());
            Ok(())
        }

        async fn find_by_hash(&self, hash: &str) -> Result<Invoice, PaymentRepositoryError> {
            let store = self.invoices.lock().unwrap();
            store
                .get(hash)
                .cloned()
                .ok_or(PaymentRepositoryError::NotFound)
        }

        async fn list_for_user(
            &self,
            user_id: Uuid,
        ) -> Result<Vec<Invoice>, PaymentRepositoryError> {
            let store = self.invoices.lock().unwrap();
            Ok(store
                .values()
                .filter(|i| i.user_id == user_id)
                .cloned()
                .collect())
        }

        async fn mark_settled(&self, hash: &str) -> Result<Invoice, PaymentRepositoryError> {
            let mut store = self.invoices.lock().unwrap();
            if let Some(inv) = store.get_mut(hash) {
                inv.status = InvoiceStatus::Settled;
                inv.settled_at = Some(chrono::Utc::now());
                Ok(inv.clone())
            } else {
                Err(PaymentRepositoryError::NotFound)
            }
        }
    }

    #[derive(Default)]
    struct MockPaymentRepository {
        payments: Mutex<HashMap<PaymentId, Payment>>,
    }

    #[async_trait]
    impl PaymentRepository for MockPaymentRepository {
        async fn create(&self, payment: &Payment) -> Result<(), PaymentRepositoryError> {
            let mut store = self.payments.lock().unwrap();
            if store
                .values()
                .any(|p| p.idempotency_key == payment.idempotency_key)
            {
                return Err(PaymentRepositoryError::Conflict(
                    "idempotency key exists".to_string(),
                ));
            }
            store.insert(payment.id, payment.clone());
            Ok(())
        }

        async fn find_by_idempotency_key(
            &self,
            key: Uuid,
        ) -> Result<Option<Payment>, PaymentRepositoryError> {
            let store = self.payments.lock().unwrap();
            Ok(store.values().find(|p| p.idempotency_key == key).cloned())
        }

        async fn list_for_user(
            &self,
            user_id: Uuid,
        ) -> Result<Vec<Payment>, PaymentRepositoryError> {
            let store = self.payments.lock().unwrap();
            Ok(store
                .values()
                .filter(|p| p.user_id == user_id)
                .cloned()
                .collect())
        }

        async fn mark_succeeded(
            &self,
            id: PaymentId,
            preimage: &str,
            fee_msat: u64,
        ) -> Result<(), PaymentRepositoryError> {
            let mut store = self.payments.lock().unwrap();
            if let Some(p) = store.get_mut(&id) {
                p.status = PaymentStatus::Succeeded;
                p.preimage = Some(preimage.to_string());
                p.fee_msat = fee_msat;
                Ok(())
            } else {
                Err(PaymentRepositoryError::NotFound)
            }
        }

        async fn mark_failed(
            &self,
            id: PaymentId,
            reason: &str,
        ) -> Result<(), PaymentRepositoryError> {
            let mut store = self.payments.lock().unwrap();
            if let Some(p) = store.get_mut(&id) {
                p.status = PaymentStatus::Failed;
                p.failure_reason = Some(reason.to_string());
                Ok(())
            } else {
                Err(PaymentRepositoryError::NotFound)
            }
        }
    }

    fn build_service() -> (
        PaymentService,
        Arc<MockInvoiceRepository>,
        Arc<MockPaymentRepository>,
    ) {
        let provider = Arc::new(MockLightningProvider::new());
        let invoices = Arc::new(MockInvoiceRepository::default());
        let payments = Arc::new(MockPaymentRepository::default());
        let service = PaymentService::new(provider, invoices.clone(), payments.clone());
        (service, invoices, payments)
    }

    #[test]
    fn test_payment_service_error_display() {
        assert_eq!(
            format!("{}", PaymentServiceError::NotFound),
            "invoice not found"
        );
        assert_eq!(
            format!(
                "{}",
                PaymentServiceError::Conflict("duplicate hash".to_string())
            ),
            "conflict: duplicate hash"
        );
        assert_eq!(
            format!(
                "{}",
                PaymentServiceError::Internal(anyhow::anyhow!("db error"))
            ),
            "internal error: db error"
        );
    }

    #[tokio::test]
    async fn test_get_invoice_not_found() {
        let (service, _, _) = build_service();
        let res = service.get_invoice("nonexistent_hash").await;
        assert!(matches!(
            res,
            Err(PaymentServiceError::Repository(
                PaymentRepositoryError::NotFound
            ))
        ));
    }

    #[tokio::test]
    async fn test_process_settlement_not_found() {
        let (service, _, _) = build_service();
        let res = service.process_settlement("nonexistent_hash").await;
        assert!(res.is_ok());
    }

    #[tokio::test]
    async fn test_create_and_get_deposit_invoice() {
        let (service, _, _) = build_service();
        let user_id = Uuid::new_v4();

        let inv = service
            .create_deposit_invoice(user_id, 100_000, "Subscription".to_string(), 3600)
            .await
            .unwrap();

        assert_eq!(inv.user_id, user_id);
        assert_eq!(inv.amount_msat, 100_000);

        let fetched = service.get_invoice(&inv.payment_hash).await.unwrap();
        assert_eq!(fetched.id, inv.id);

        let user_invoices = service.list_user_invoices(user_id).await.unwrap();
        assert_eq!(user_invoices.len(), 1);
    }

    #[tokio::test]
    async fn test_process_settlement_without_ledger() {
        let (service, invoices, _) = build_service();
        let user_id = Uuid::new_v4();

        let inv = service
            .create_deposit_invoice(user_id, 200_000, "Deposit".to_string(), 3600)
            .await
            .unwrap();

        service.process_settlement(&inv.payment_hash).await.unwrap();

        let settled = invoices.find_by_hash(&inv.payment_hash).await.unwrap();
        assert_eq!(settled.status, InvoiceStatus::Settled);

        // Re-settling an already settled invoice returns Ok(()) safely
        let res = service.process_settlement(&inv.payment_hash).await;
        assert!(res.is_ok());
    }

    #[tokio::test]
    async fn test_send_payment_happy_path() {
        let (service, _, _payments) = build_service();
        let user_id = Uuid::new_v4();
        let idem_key = Uuid::new_v4();

        let pay = service
            .send_payment(user_id, "lnbc100n...".to_string(), 100_000, idem_key)
            .await
            .unwrap();

        assert_eq!(pay.status, PaymentStatus::Succeeded);
        assert!(pay.preimage.is_some());

        let user_payments = service.list_user_payments(user_id).await.unwrap();
        assert_eq!(user_payments.len(), 1);
        assert_eq!(user_payments[0].idempotency_key, idem_key);

        // Re-sending with same idempotency key returns existing payment
        let replayed = service
            .send_payment(user_id, "lnbc100n...".to_string(), 100_000, idem_key)
            .await
            .unwrap();

        assert_eq!(replayed.id, pay.id);
    }

    #[tokio::test]
    async fn test_get_node_info() {
        let (service, _, _) = build_service();
        let node_info = service.get_node_info().await.unwrap();
        assert_eq!(node_info.alias, "HavenPay-MockNode");
        assert_eq!(node_info.num_channels, 10);
        assert_eq!(node_info.block_height, 850000);
    }
}
