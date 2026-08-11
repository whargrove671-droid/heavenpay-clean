// Copyright (c) 2026 HavenPay Technologies Limited

use havenpay_treasury::{
    domain::{
        approval::{ApprovalRequest, ApprovalStatus},
        policy::PolicyRule,
    },
    repository::{approval_repo::ApprovalRepository, policy_repo::PolicyRepository},
    TreasuryService,
};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Default)]
struct MemoryPolicyRepo {
    rules: std::sync::Mutex<Vec<PolicyRule>>,
}

#[async_trait::async_trait]
impl PolicyRepository for MemoryPolicyRepo {
    async fn create(
        &self,
        rule: &PolicyRule,
    ) -> Result<(), havenpay_treasury::repository::policy_repo::TreasuryRepositoryError> {
        self.rules.lock().unwrap().push(rule.clone());
        Ok(())
    }

    async fn list_all(
        &self,
    ) -> Result<Vec<PolicyRule>, havenpay_treasury::repository::policy_repo::TreasuryRepositoryError>
    {
        Ok(self.rules.lock().unwrap().clone())
    }

    async fn evaluate_for_amount(
        &self,
        amount_msat: u64,
    ) -> Result<
        Option<PolicyRule>,
        havenpay_treasury::repository::policy_repo::TreasuryRepositoryError,
    > {
        let rules = self.rules.lock().unwrap();
        Ok(rules.iter().find(|r| r.matches(amount_msat)).cloned())
    }
}

#[derive(Default)]
struct MemoryApprovalRepo {
    requests: std::sync::Mutex<Vec<ApprovalRequest>>,
}

#[async_trait::async_trait]
impl ApprovalRepository for MemoryApprovalRepo {
    async fn create(
        &self,
        request: &ApprovalRequest,
    ) -> Result<(), havenpay_treasury::repository::policy_repo::TreasuryRepositoryError> {
        self.requests.lock().unwrap().push(request.clone());
        Ok(())
    }

    async fn find_by_id(
        &self,
        id: havenpay_treasury::ApprovalRequestId,
    ) -> Result<ApprovalRequest, havenpay_treasury::repository::policy_repo::TreasuryRepositoryError>
    {
        let list = self.requests.lock().unwrap();
        list.iter()
            .find(|r| r.id == id)
            .cloned()
            .ok_or(havenpay_treasury::repository::policy_repo::TreasuryRepositoryError::NotFound)
    }

    async fn list_pending(
        &self,
    ) -> Result<
        Vec<ApprovalRequest>,
        havenpay_treasury::repository::policy_repo::TreasuryRepositoryError,
    > {
        let list = self.requests.lock().unwrap();
        Ok(list
            .iter()
            .filter(|r| r.status == ApprovalStatus::Pending)
            .cloned()
            .collect())
    }

    async fn add_signature(
        &self,
        request_id: havenpay_treasury::ApprovalRequestId,
        _admin_id: Uuid,
    ) -> Result<ApprovalRequest, havenpay_treasury::repository::policy_repo::TreasuryRepositoryError>
    {
        let mut list = self.requests.lock().unwrap();
        if let Some(r) = list.iter_mut().find(|r| r.id == request_id) {
            r.current_approvals += 1;
            if r.current_approvals >= r.required_approvals {
                r.status = ApprovalStatus::Approved;
            }
            Ok(r.clone())
        } else {
            Err(havenpay_treasury::repository::policy_repo::TreasuryRepositoryError::NotFound)
        }
    }
}

#[tokio::test]
async fn test_policy_matching_and_fee_calculation() {
    let policy_repo = Arc::new(MemoryPolicyRepo::default());
    let approval_repo = Arc::new(MemoryApprovalRepo::default());

    let rule = PolicyRule::new(
        "Standard 1%".to_string(),
        0,
        Some(1_000_000_000),
        100,
        false,
    );
    policy_repo.create(&rule).await.unwrap();

    let service = TreasuryService::new(policy_repo, approval_repo);

    let matched = service.evaluate_policy(500_000_000).await.unwrap();
    assert!(matched.is_some());
    let rule = matched.unwrap();
    assert_eq!(rule.calculate_fee_msat(500_000_000), 5_000_000); // 1% of 500M msat = 5M msat
}

#[tokio::test]
async fn test_multi_sig_approval_workflow() {
    let policy_repo = Arc::new(MemoryPolicyRepo::default());
    let approval_repo = Arc::new(MemoryApprovalRepo::default());

    let service = TreasuryService::new(policy_repo, approval_repo);

    let requester = Uuid::new_v4();
    let admin1 = Uuid::new_v4();
    let admin2 = Uuid::new_v4();

    let req = service
        .submit_approval_request(
            requester,
            "large_payout".to_string(),
            serde_json::json!({ "amount_msat": 2_000_000_000 }),
            2,
        )
        .await
        .unwrap();

    assert_eq!(req.status, ApprovalStatus::Pending);

    // Admin 1 signs (1/2)
    let s1 = service.approve_request(req.id, admin1).await.unwrap();
    assert_eq!(s1.status, ApprovalStatus::Pending);

    // Admin 2 signs (2/2 -> Approved)
    let s2 = service.approve_request(req.id, admin2).await.unwrap();
    assert_eq!(s2.status, ApprovalStatus::Approved);
}
