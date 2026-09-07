//! Primary Chaumian Ecash Mint service implementation.

use std::sync::Arc;
use thiserror::Error;
use uuid::Uuid;

use crate::{
    crypto::{point_from_hex, point_to_hex, sign_blinded, verify_proof},
    domain::{
        BlindSignature, BlindedMessage, Keyset, MeltQuote, MeltQuoteState, MintKeyset, MintQuote,
        MintQuoteState, Proof,
    },
    repository::{MeltQuoteRepository, MintQuoteRepository, SpentSecretRepository},
};
use havenpay_ledger::{EntryDirection, LedgerService, Money};
use havenpay_payments::provider::LightningProvider;

/// Maximum allowable inputs or outputs per batch to protect against uncontrolled memory allocation and DoS.
pub const MAX_BATCH_SIZE: usize = 1024;

#[derive(Debug, Error)]
pub enum MintServiceError {
    #[error("quote not found")]
    QuoteNotFound,
    #[error("quote expired")]
    QuoteExpired,
    #[error("quote already processed or not paid")]
    InvalidQuoteState(String),
    #[error("amount mismatch: expected {expected}, provided {provided}")]
    AmountMismatch { expected: u64, provided: u64 },
    #[error("cryptographic error: {0}")]
    Crypto(String),
    #[error("double-spend detected: secret {0} already spent")]
    DoubleSpend(String),
    #[error("invalid proof signature for secret {0}")]
    InvalidSignature(String),
    #[error("keyset not found or inactive: {0}")]
    InvalidKeyset(String),
    #[error("lightning payment failed: {0}")]
    LightningFailed(String),
    #[error("repository error: {0}")]
    Repository(String),
    #[error("ledger error: {0}")]
    Ledger(String),
    #[error("batch size {size} exceeds maximum allowable limit of {max}")]
    ExcessiveBatchSize { size: usize, max: usize },
}

#[derive(Clone)]
pub struct MintService {
    active_keyset: MintKeyset,
    spent_secrets: Arc<dyn SpentSecretRepository>,
    mint_quotes: Arc<dyn MintQuoteRepository>,
    melt_quotes: Arc<dyn MeltQuoteRepository>,
    lightning: Arc<dyn LightningProvider>,
    ledger: Option<LedgerService>,
    fee_percent: u64,
}

impl MintService {
    pub fn new(
        active_keyset: MintKeyset,
        spent_secrets: Arc<dyn SpentSecretRepository>,
        mint_quotes: Arc<dyn MintQuoteRepository>,
        melt_quotes: Arc<dyn MeltQuoteRepository>,
        lightning: Arc<dyn LightningProvider>,
        fee_percent: u64,
    ) -> Self {
        Self {
            active_keyset,
            spent_secrets,
            mint_quotes,
            melt_quotes,
            lightning,
            ledger: None,
            fee_percent,
        }
    }

    pub fn with_ledger(mut self, ledger: LedgerService) -> Self {
        self.ledger = Some(ledger);
        self
    }

    /// Return public information for the active keyset (NUT-01).
    pub fn active_keyset(&self) -> &Keyset {
        &self.active_keyset.keyset
    }

    /// List all keysets (NUT-02).
    pub fn list_keysets(&self) -> Vec<Keyset> {
        vec![self.active_keyset.keyset.clone()]
    }

    /// Create a new mint quote (deposit request) via Lightning (NUT-04).
    pub async fn create_mint_quote(
        &self,
        amount_sats: u64,
        ttl_secs: u64,
    ) -> Result<MintQuote, MintServiceError> {
        let invoice_res = self
            .lightning
            .create_invoice(
                amount_sats * 1000,
                &format!("HavenPay Ecash Deposit ({} sats)", amount_sats),
                ttl_secs as u32,
            )
            .await
            .map_err(|e| MintServiceError::LightningFailed(e.to_string()))?;

        let quote = MintQuote::new(
            amount_sats,
            self.fee_percent,
            invoice_res.payment_hash,
            invoice_res.bolt11,
            ttl_secs,
        );

        self.mint_quotes
            .save(&quote)
            .await
            .map_err(|e| MintServiceError::Repository(e.to_string()))?;

        tracing::info!(
            quote_id = %quote.id,
            amount_sats,
            fee_sats = quote.fee_sats,
            net_sats = quote.net_sats,
            "created ecash mint quote"
        );

        Ok(quote)
    }

    /// Get a mint quote by ID (NUT-04).
    pub async fn get_mint_quote(&self, id: Uuid) -> Result<MintQuote, MintServiceError> {
        self.mint_quotes
            .find_by_id(id)
            .await
            .map_err(|e| MintServiceError::Repository(e.to_string()))?
            .ok_or(MintServiceError::QuoteNotFound)
    }

    /// Mint tokens after invoice is paid (NUT-04).
    pub async fn mint_tokens(
        &self,
        quote_id: Uuid,
        outputs: Vec<BlindedMessage>,
    ) -> Result<Vec<BlindSignature>, MintServiceError> {
        let quote = self.get_mint_quote(quote_id).await?;

        if outputs.len() > MAX_BATCH_SIZE {
            return Err(MintServiceError::ExcessiveBatchSize {
                size: outputs.len(),
                max: MAX_BATCH_SIZE,
            });
        }

        if quote.state == MintQuoteState::Issued {
            return Err(MintServiceError::InvalidQuoteState(
                "tokens already issued for this quote".to_string(),
            ));
        }

        // Validate total output amount matches quote net sats
        let total_output: u64 = outputs.iter().map(|b| b.amount).sum();
        if total_output != quote.net_sats {
            return Err(MintServiceError::AmountMismatch {
                expected: quote.net_sats,
                provided: total_output,
            });
        }

        // Post financial entries to Ledger (if enabled)
        if let Some(ledger) = &self.ledger {
            let accounts = ledger
                .list_accounts()
                .await
                .map_err(|e| MintServiceError::Ledger(e.to_string()))?;

            let liquidity_acc = accounts.iter().find(|a| a.code == "1000");
            let ecash_acc = accounts.iter().find(|a| a.code == "2010");
            let fee_acc = accounts.iter().find(|a| a.code == "4000");

            if let (Some(liq), Some(ecash), Some(fee)) = (liquidity_acc, ecash_acc, fee_acc) {
                let idempotency_key = Uuid::new_v5(&Uuid::NAMESPACE_OID, quote_id.as_bytes());
                let lines = vec![
                    (
                        liq.id,
                        EntryDirection::Debit,
                        Money::new(quote.amount_sats as i64),
                    ),
                    (
                        ecash.id,
                        EntryDirection::Credit,
                        Money::new(quote.net_sats as i64),
                    ),
                    (
                        fee.id,
                        EntryDirection::Credit,
                        Money::new(quote.fee_sats as i64),
                    ),
                ];

                if let Err(e) = ledger
                    .post_transaction(
                        idempotency_key,
                        format!("Ecash Mint Settlement Quote {quote_id}"),
                        lines,
                    )
                    .await
                {
                    tracing::error!(error = %e, quote_id = %quote_id, "failed to post ecash mint to ledger");
                    return Err(MintServiceError::Ledger(e.to_string()));
                }
            }
        }

        // Sign blinded messages
        let mut signatures = Vec::with_capacity(outputs.len().min(MAX_BATCH_SIZE));
        for msg in &outputs {
            let sk = self.active_keyset.get_privkey(msg.amount).ok_or_else(|| {
                MintServiceError::InvalidKeyset(format!("no key for amount {}", msg.amount))
            })?;

            let b_prime =
                point_from_hex(&msg.B_).map_err(|e| MintServiceError::Crypto(e.to_string()))?;

            let k_scalar = *sk.to_nonzero_scalar();
            let c_prime = sign_blinded(&b_prime, &k_scalar);
            let c_prime_hex = point_to_hex(&c_prime);

            signatures.push(BlindSignature {
                amount: msg.amount,
                id: self.active_keyset.keyset.id.clone(),
                C_: c_prime_hex,
            });
        }

        // Update quote state to Issued
        self.mint_quotes
            .update_state(quote_id, MintQuoteState::Issued)
            .await
            .map_err(|e| MintServiceError::Repository(e.to_string()))?;

        tracing::info!(quote_id = %quote_id, count = signatures.len(), "ecash tokens minted successfully");

        Ok(signatures)
    }

    /// Create a melt quote (withdrawal request) (NUT-05).
    pub async fn create_melt_quote(
        &self,
        bolt11: String,
        ttl_secs: u64,
    ) -> Result<MeltQuote, MintServiceError> {
        // In real Lightning, we parse bolt11 amount. Here we use 1000 sats as sample estimate if not parsed.
        let estimated_amount = 1000u64;
        let fee_reserve = 10u64; // 1% routing fee reserve estimate

        let quote = MeltQuote::new(estimated_amount, fee_reserve, bolt11, ttl_secs);
        self.melt_quotes
            .save(&quote)
            .await
            .map_err(|e| MintServiceError::Repository(e.to_string()))?;

        Ok(quote)
    }

    /// Melt tokens to pay a Lightning invoice (NUT-05).
    pub async fn melt_tokens(
        &self,
        quote_id: Uuid,
        inputs: Vec<Proof>,
    ) -> Result<MeltQuote, MintServiceError> {
        if inputs.len() > MAX_BATCH_SIZE {
            return Err(MintServiceError::ExcessiveBatchSize {
                size: inputs.len(),
                max: MAX_BATCH_SIZE,
            });
        }

        let quote = self
            .melt_quotes
            .find_by_id(quote_id)
            .await
            .map_err(|e| MintServiceError::Repository(e.to_string()))?
            .ok_or(MintServiceError::QuoteNotFound)?;

        if quote.state != MeltQuoteState::Pending {
            return Err(MintServiceError::InvalidQuoteState(
                "melt quote is not pending".to_string(),
            ));
        }

        // 1. Verify proofs (crypto signatures + non-spent)
        self.verify_proofs(&inputs).await?;

        // 2. Mark secrets as spent atomically in DB
        let secrets_to_mark: Vec<(String, String, u64)> = inputs
            .iter()
            .map(|p| (p.secret.clone(), p.id.0.clone(), p.amount))
            .collect();

        self.spent_secrets
            .mark_spent(&secrets_to_mark)
            .await
            .map_err(|e| match e {
                crate::repository::SpentSecretError::AlreadySpent(s) => {
                    MintServiceError::DoubleSpend(s)
                }
                other => MintServiceError::Repository(other.to_string()),
            })?;

        // 3. Pay Lightning invoice
        let pay_res = match self.lightning.pay_invoice(&quote.bolt11).await {
            Ok(res) => res,
            Err(e) => {
                // Roll back spent secrets on payment failure so user retains their ecash tokens
                self.spent_secrets.unmark_spent(&secrets_to_mark).await.ok();
                self.melt_quotes
                    .update_state(quote_id, MeltQuoteState::Failed, None)
                    .await
                    .ok();
                return Err(MintServiceError::LightningFailed(e.to_string()));
            }
        };

        // 4. Ledger posting on melt
        let total_burned: u64 = inputs.iter().map(|p| p.amount).sum();
        if let Some(ledger) = &self.ledger {
            if let Ok(accounts) = ledger.list_accounts().await {
                let liquidity_acc = accounts.iter().find(|a| a.code == "1000");
                let ecash_acc = accounts.iter().find(|a| a.code == "2010");

                if let (Some(liq), Some(ecash)) = (liquidity_acc, ecash_acc) {
                    let idempotency_key = Uuid::new_v5(&Uuid::NAMESPACE_OID, quote_id.as_bytes());
                    let lines = vec![
                        (
                            ecash.id,
                            EntryDirection::Debit,
                            Money::new(total_burned as i64),
                        ),
                        (
                            liq.id,
                            EntryDirection::Credit,
                            Money::new(total_burned as i64),
                        ),
                    ];

                    if let Err(e) = ledger
                        .post_transaction(
                            idempotency_key,
                            format!("Ecash Melt Quote {quote_id}"),
                            lines,
                        )
                        .await
                    {
                        tracing::error!(error = %e, quote_id = %quote_id, "failed to post ecash melt to ledger");
                    }
                }
            }
        }

        // 5. Update quote state
        self.melt_quotes
            .update_state(
                quote_id,
                MeltQuoteState::Paid,
                Some(pay_res.preimage.clone()),
            )
            .await
            .map_err(|e| MintServiceError::Repository(e.to_string()))?;

        let mut updated = quote;
        updated.state = MeltQuoteState::Paid;
        updated.payment_preimage = Some(pay_res.preimage);

        Ok(updated)
    }

    /// Swap input proofs for new blinded output messages (NUT-03).
    pub async fn swap(
        &self,
        inputs: Vec<Proof>,
        outputs: Vec<BlindedMessage>,
    ) -> Result<Vec<BlindSignature>, MintServiceError> {
        if inputs.len() > MAX_BATCH_SIZE {
            return Err(MintServiceError::ExcessiveBatchSize {
                size: inputs.len(),
                max: MAX_BATCH_SIZE,
            });
        }
        if outputs.len() > MAX_BATCH_SIZE {
            return Err(MintServiceError::ExcessiveBatchSize {
                size: outputs.len(),
                max: MAX_BATCH_SIZE,
            });
        }

        let input_sum: u64 = inputs.iter().map(|p| p.amount).sum();
        let output_sum: u64 = outputs.iter().map(|b| b.amount).sum();

        if input_sum != output_sum {
            return Err(MintServiceError::AmountMismatch {
                expected: input_sum,
                provided: output_sum,
            });
        }

        // 1. Verify input proofs
        self.verify_proofs(&inputs).await?;

        // 2. Mark input secrets as spent
        let secrets_to_mark: Vec<(String, String, u64)> = inputs
            .iter()
            .map(|p| (p.secret.clone(), p.id.0.clone(), p.amount))
            .collect();

        self.spent_secrets
            .mark_spent(&secrets_to_mark)
            .await
            .map_err(|e| match e {
                crate::repository::SpentSecretError::AlreadySpent(s) => {
                    MintServiceError::DoubleSpend(s)
                }
                other => MintServiceError::Repository(other.to_string()),
            })?;

        // 3. Sign output blinded messages
        let mut signatures = Vec::with_capacity(outputs.len().min(MAX_BATCH_SIZE));
        for msg in &outputs {
            let sk = self.active_keyset.get_privkey(msg.amount).ok_or_else(|| {
                MintServiceError::InvalidKeyset(format!("no key for amount {}", msg.amount))
            })?;

            let b_prime =
                point_from_hex(&msg.B_).map_err(|e| MintServiceError::Crypto(e.to_string()))?;

            let k_scalar = *sk.to_nonzero_scalar();
            let c_prime = sign_blinded(&b_prime, &k_scalar);
            let c_prime_hex = point_to_hex(&c_prime);

            signatures.push(BlindSignature {
                amount: msg.amount,
                id: self.active_keyset.keyset.id.clone(),
                C_: c_prime_hex,
            });
        }

        Ok(signatures)
    }

    /// Check state of token secrets (NUT-07).
    pub async fn check_state(
        &self,
        secrets: &[String],
    ) -> Result<Vec<(String, bool)>, MintServiceError> {
        if secrets.len() > MAX_BATCH_SIZE {
            return Err(MintServiceError::ExcessiveBatchSize {
                size: secrets.len(),
                max: MAX_BATCH_SIZE,
            });
        }

        let spent = self
            .spent_secrets
            .check_spent(secrets)
            .await
            .map_err(|e| MintServiceError::Repository(e.to_string()))?;

        let spent_set: std::collections::HashSet<_> = spent.into_iter().collect();

        Ok(secrets
            .iter()
            .map(|s| (s.clone(), spent_set.contains(s)))
            .collect())
    }

    /// Helper to verify a batch of proofs.
    async fn verify_proofs(&self, proofs: &[Proof]) -> Result<(), MintServiceError> {
        if proofs.len() > MAX_BATCH_SIZE {
            return Err(MintServiceError::ExcessiveBatchSize {
                size: proofs.len(),
                max: MAX_BATCH_SIZE,
            });
        }

        for proof in proofs {
            let sk = self
                .active_keyset
                .get_privkey(proof.amount)
                .ok_or_else(|| {
                    MintServiceError::InvalidKeyset(format!("invalid amount {}", proof.amount))
                })?;

            let c_point =
                point_from_hex(&proof.C).map_err(|e| MintServiceError::Crypto(e.to_string()))?;

            let k_scalar = *sk.to_nonzero_scalar();
            if !verify_proof(proof.secret.as_bytes(), &c_point, &k_scalar) {
                return Err(MintServiceError::InvalidSignature(proof.secret.clone()));
            }

            if self
                .spent_secrets
                .is_spent(&proof.secret)
                .await
                .map_err(|e| MintServiceError::Repository(e.to_string()))?
            {
                return Err(MintServiceError::DoubleSpend(proof.secret.clone()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_batch_size_limit_constant() {
        assert_eq!(MAX_BATCH_SIZE, 1024);
    }

    #[test]
    fn test_excessive_batch_size_display() {
        let err = MintServiceError::ExcessiveBatchSize {
            size: 2000,
            max: 1024,
        };
        assert_eq!(
            err.to_string(),
            "batch size 2000 exceeds maximum allowable limit of 1024"
        );
    }
}
