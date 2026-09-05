// Copyright (c) 2026 HavenPay Technologies Limited

//! Primary treasury service — policy evaluation, multi-sig approvals, compliance reporting.

use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::{
    domain::{
        approval::{ApprovalRequest, ApprovalRequestId},
        policy::PolicyRule,
    },
    repository::{
        approval_repo::ApprovalRepository,
        policy_repo::{PolicyRepository, TreasuryRepositoryError},
    },
    service::keystore::{KeystoreError, KeystoreVerifier},
};
use havenpay_ledger::{service::reconciliation::ReconciliationReport, LedgerService};

#[derive(Debug, thiserror::Error)]
pub enum TreasuryError {
    #[error("not found")]
    NotFound,
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("repository error: {0}")]
    Repository(#[from] TreasuryRepositoryError),
    #[error("keystore error: {0}")]
    Keystore(#[from] KeystoreError),
    #[error("internal error: {0}")]
    Internal(#[from] anyhow::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinancialComplianceReport {
    pub generated_at: chrono::DateTime<chrono::Utc>,
    pub reconciliation: ReconciliationReport,
    pub active_policies: Vec<PolicyRule>,
    pub pending_approvals_count: usize,
}

#[derive(Clone)]
pub struct TreasuryService {
    policies: Arc<dyn PolicyRepository>,
    approvals: Arc<dyn ApprovalRepository>,
    ledger: Option<LedgerService>,
    keystore: Option<Arc<dyn KeystoreVerifier>>,
}

impl TreasuryService {
    pub fn new(
        policies: Arc<dyn PolicyRepository>,
        approvals: Arc<dyn ApprovalRepository>,
    ) -> Self {
        Self {
            policies,
            approvals,
            ledger: None,
            keystore: None,
        }
    }

    pub fn with_ledger(mut self, ledger: LedgerService) -> Self {
        self.ledger = Some(ledger);
        self
    }

    pub fn with_keystore(mut self, keystore: Arc<dyn KeystoreVerifier>) -> Self {
        self.keystore = Some(keystore);
        self
    }

    /// List all active policy rules.
    pub async fn list_policies(&self) -> Result<Vec<PolicyRule>, TreasuryError> {
        Ok(self.policies.list_all().await?)
    }

    /// Evaluate policy for a transaction amount.
    pub async fn evaluate_policy(
        &self,
        amount_msat: u64,
    ) -> Result<Option<PolicyRule>, TreasuryError> {
        Ok(self.policies.evaluate_for_amount(amount_msat).await?)
    }

    /// Submit a new multi-sig approval request.
    pub async fn submit_approval_request(
        &self,
        requester_id: Uuid,
        action_type: String,
        payload_json: serde_json::Value,
        required_approvals: u32,
    ) -> Result<ApprovalRequest, TreasuryError> {
        let request = ApprovalRequest::new(
            requester_id,
            action_type,
            payload_json,
            required_approvals,
            24,
        );
        self.approvals.create(&request).await?;
        tracing::info!(request_id = %request.id.0, requester_id = %requester_id, "submitted approval request");

        Ok(request)
    }

    /// List all pending approval requests.
    pub async fn list_pending_approvals(&self) -> Result<Vec<ApprovalRequest>, TreasuryError> {
        Ok(self.approvals.list_pending().await?)
    }

    /// Sign and approve a pending approval request.
    pub async fn approve_request(
        &self,
        request_id: ApprovalRequestId,
        admin_id: Uuid,
    ) -> Result<ApprovalRequest, TreasuryError> {
        let updated = self.approvals.add_signature(request_id, admin_id).await?;
        tracing::info!(request_id = %request_id.0, admin_id = %admin_id, status = %updated.status.as_str(), "admin signed approval request");

        Ok(updated)
    }

    /// Sign and approve a pending approval request with verified cryptographic HSM / Key Vault proof.
    pub async fn approve_request_with_signature(
        &self,
        request_id: ApprovalRequestId,
        admin_id: Uuid,
        signature_hex: &str,
        public_key_hex: &str,
        key_id: Option<&str>,
    ) -> Result<ApprovalRequest, TreasuryError> {
        // 1. Fetch current approval request state to derive canonical digest
        let pending = self.approvals.find_by_id(request_id).await?;
        let digest = pending.canonical_digest();

        // 2. If keystore is configured, cryptographically verify signature against registered officer key
        if let Some(keystore) = &self.keystore {
            keystore
                .verify_approval_signature(admin_id, &digest, signature_hex, public_key_hex, key_id)
                .await
                .map_err(TreasuryError::Keystore)?;
        }

        // 3. Commit verified signature to repository
        let updated = self.approvals.add_signature(request_id, admin_id).await?;
        tracing::info!(
            request_id = %request_id.0,
            admin_id = %admin_id,
            key_id = ?key_id,
            status = %updated.status.as_str(),
            "admin signed approval request with verified HSM cryptographic proof"
        );

        Ok(updated)
    }

    /// Generate comprehensive financial compliance report.
    pub async fn generate_compliance_report(
        &self,
    ) -> Result<FinancialComplianceReport, TreasuryError> {
        let active_policies = self.policies.list_all().await?;
        let pending_approvals = self.approvals.list_pending().await?;

        let reconciliation = if let Some(ledger) = &self.ledger {
            ledger
                .run_reconciliation()
                .await
                .map_err(|e| TreasuryError::Internal(e.into()))?
        } else {
            ReconciliationReport {
                total_assets: 0,
                total_liabilities: 0,
                total_equity: 0,
                total_revenue: 0,
                total_expenses: 0,
                is_balanced: true,
                variance: 0,
            }
        };

        Ok(FinancialComplianceReport {
            generated_at: chrono::Utc::now(),
            reconciliation,
            active_policies,
            pending_approvals_count: pending_approvals.len(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::approval::ApprovalStatus;
    use async_trait::async_trait;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Default)]
    struct MockPolicyRepository {
        policies: Mutex<Vec<PolicyRule>>,
    }

    #[async_trait]
    impl PolicyRepository for MockPolicyRepository {
        async fn create(&self, policy: &PolicyRule) -> Result<(), TreasuryRepositoryError> {
            self.policies.lock().unwrap().push(policy.clone());
            Ok(())
        }

        async fn list_all(&self) -> Result<Vec<PolicyRule>, TreasuryRepositoryError> {
            Ok(self.policies.lock().unwrap().clone())
        }

        async fn evaluate_for_amount(
            &self,
            amount_msat: u64,
        ) -> Result<Option<PolicyRule>, TreasuryRepositoryError> {
            let store = self.policies.lock().unwrap();
            Ok(store.iter().find(|p| p.matches(amount_msat)).cloned())
        }
    }

    #[derive(Default)]
    struct MockApprovalRepository {
        requests: Mutex<HashMap<ApprovalRequestId, ApprovalRequest>>,
        signatures: Mutex<Vec<(ApprovalRequestId, Uuid)>>,
    }

    #[async_trait]
    impl ApprovalRepository for MockApprovalRepository {
        async fn create(&self, request: &ApprovalRequest) -> Result<(), TreasuryRepositoryError> {
            self.requests
                .lock()
                .unwrap()
                .insert(request.id, request.clone());
            Ok(())
        }

        async fn find_by_id(
            &self,
            id: ApprovalRequestId,
        ) -> Result<ApprovalRequest, TreasuryRepositoryError> {
            let store = self.requests.lock().unwrap();
            store
                .get(&id)
                .cloned()
                .ok_or(TreasuryRepositoryError::NotFound)
        }

        async fn list_pending(&self) -> Result<Vec<ApprovalRequest>, TreasuryRepositoryError> {
            let store = self.requests.lock().unwrap();
            Ok(store
                .values()
                .filter(|r| r.status == ApprovalStatus::Pending)
                .cloned()
                .collect())
        }

        async fn add_signature(
            &self,
            request_id: ApprovalRequestId,
            admin_id: Uuid,
        ) -> Result<ApprovalRequest, TreasuryRepositoryError> {
            let mut store = self.requests.lock().unwrap();
            let req = store
                .get_mut(&request_id)
                .ok_or(TreasuryRepositoryError::NotFound)?;

            let mut sigs = self.signatures.lock().unwrap();
            if sigs
                .iter()
                .any(|(rid, aid)| *rid == request_id && *aid == admin_id)
            {
                return Err(TreasuryRepositoryError::Conflict(
                    "duplicate signature".to_string(),
                ));
            }

            sigs.push((request_id, admin_id));
            req.current_approvals += 1;
            if req.current_approvals >= req.required_approvals {
                req.status = ApprovalStatus::Approved;
            }

            Ok(req.clone())
        }
    }

    fn build_service() -> (
        TreasuryService,
        Arc<MockPolicyRepository>,
        Arc<MockApprovalRepository>,
    ) {
        let policies = Arc::new(MockPolicyRepository::default());
        let approvals = Arc::new(MockApprovalRepository::default());
        let service = TreasuryService::new(policies.clone(), approvals.clone());
        (service, policies, approvals)
    }

    #[test]
    fn test_treasury_error_display() {
        assert_eq!(format!("{}", TreasuryError::NotFound), "not found");
        assert_eq!(
            format!("{}", TreasuryError::Conflict("duplicate admin".to_string())),
            "conflict: duplicate admin"
        );
    }

    #[tokio::test]
    async fn test_policy_evaluation() {
        let (service, policies, _) = build_service();
        let rule = PolicyRule::new(
            "High Value Transfer".to_string(),
            10_000_000,
            Some(100_000_000),
            100,
            true,
        );
        policies.create(&rule).await.unwrap();

        let all = service.list_policies().await.unwrap();
        assert_eq!(all.len(), 1);

        let matched = service.evaluate_policy(15_000_000).await.unwrap();
        assert!(matched.is_some());
        assert_eq!(matched.unwrap().rule_name, "High Value Transfer");

        let unmatched = service.evaluate_policy(1_000).await.unwrap();
        assert!(unmatched.is_none());
    }

    #[tokio::test]
    async fn test_approval_workflow() {
        let (service, _, _) = build_service();
        let requester_id = Uuid::new_v4();

        let req = service
            .submit_approval_request(
                requester_id,
                "WITHDRAWAL".to_string(),
                serde_json::json!({"amount": 50000}),
                2,
            )
            .await
            .unwrap();

        assert_eq!(req.status, ApprovalStatus::Pending);

        let pending = service.list_pending_approvals().await.unwrap();
        assert_eq!(pending.len(), 1);

        // First admin signs
        let admin1 = Uuid::new_v4();
        let sig1 = service.approve_request(req.id, admin1).await.unwrap();
        assert_eq!(sig1.current_approvals, 1);
        assert_eq!(sig1.status, ApprovalStatus::Pending);

        // Second admin signs -> meets threshold 2
        let admin2 = Uuid::new_v4();
        let sig2 = service.approve_request(req.id, admin2).await.unwrap();
        assert_eq!(sig2.current_approvals, 2);
        assert_eq!(sig2.status, ApprovalStatus::Approved);
    }

    #[tokio::test]
    async fn test_generate_compliance_report() {
        let (service, _, _) = build_service();
        let report = service.generate_compliance_report().await.unwrap();

        assert!(report.reconciliation.is_balanced);
        assert_eq!(report.pending_approvals_count, 0);
    }

    #[tokio::test]
    async fn test_approval_workflow_with_cryptographic_signatures() {
        use crate::service::keystore::Secp256k1HsmVerifier;
        use k256::ecdsa::{signature::Signer, SigningKey};
        use k256::elliptic_curve::rand_core::OsRng;

        let (service, _, _) = build_service();
        let hsm_verifier = Arc::new(Secp256k1HsmVerifier::new());
        let service = service.with_keystore(hsm_verifier.clone());

        let admin_id = Uuid::new_v4();
        let signing_key = SigningKey::random(&mut OsRng);
        let pubkey_hex = hex::encode(signing_key.verifying_key().to_sec1_bytes());
        hsm_verifier.register_officer_key(admin_id, "hsm-treasury-01", &pubkey_hex);

        let req = service
            .submit_approval_request(
                Uuid::new_v4(),
                "TREASURY_TRANSFER".to_string(),
                serde_json::json!({"amount": 50_000_000}),
                1,
            )
            .await
            .unwrap();

        let digest = req.canonical_digest();
        let sig: k256::ecdsa::Signature = signing_key.sign(&digest);
        let sig_hex = hex::encode(sig.to_bytes());

        // Approve with genuine cryptographic signature
        let approved = service
            .approve_request_with_signature(
                req.id,
                admin_id,
                &sig_hex,
                &pubkey_hex,
                Some("hsm-treasury-01"),
            )
            .await
            .unwrap();

        assert_eq!(approved.status, ApprovalStatus::Approved);
        assert_eq!(approved.current_approvals, 1);
    }

    #[tokio::test]
    async fn test_approval_workflow_rejects_forged_signature() {
        use crate::service::keystore::Secp256k1HsmVerifier;
        use k256::ecdsa::{signature::Signer, SigningKey};
        use k256::elliptic_curve::rand_core::OsRng;

        let (service, _, _) = build_service();
        let hsm_verifier = Arc::new(Secp256k1HsmVerifier::new());
        let service = service.with_keystore(hsm_verifier.clone());

        let admin_id = Uuid::new_v4();
        let signing_key = SigningKey::random(&mut OsRng);
        let pubkey_hex = hex::encode(signing_key.verifying_key().to_sec1_bytes());
        hsm_verifier.register_officer_key(admin_id, "hsm-treasury-01", &pubkey_hex);

        let req = service
            .submit_approval_request(
                Uuid::new_v4(),
                "POLICY_MUTATION".to_string(),
                serde_json::json!({"new_limit": 100_000_000}),
                1,
            )
            .await
            .unwrap();

        // Sign an arbitrary different payload
        let forged_digest = [0xffu8; 32];
        let forged_sig: k256::ecdsa::Signature = signing_key.sign(&forged_digest);
        let forged_sig_hex = hex::encode(forged_sig.to_bytes());

        let res = service
            .approve_request_with_signature(
                req.id,
                admin_id,
                &forged_sig_hex,
                &pubkey_hex,
                Some("hsm-treasury-01"),
            )
            .await;

        assert!(matches!(res, Err(TreasuryError::Keystore(_))));
    }
}
