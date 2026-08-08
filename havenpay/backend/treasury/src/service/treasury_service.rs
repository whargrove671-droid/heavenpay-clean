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
        }
    }

    pub fn with_ledger(mut self, ledger: LedgerService) -> Self {
        self.ledger = Some(ledger);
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
