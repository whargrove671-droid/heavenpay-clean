// Copyright (c) 2026 HavenPay Technologies Limited

//! HavenPay treasury management, fee policy engine, multi-sig approvals, and compliance reporting.

pub mod domain;
pub mod repository;
pub mod service;

pub use domain::{
    approval::{ApprovalRequest, ApprovalRequestId, ApprovalSignature, ApprovalStatus},
    policy::{PolicyRule, PolicyRuleId},
};
pub use repository::{
    approval_repo::{ApprovalRepository, PgApprovalRepository},
    policy_repo::{PgPolicyRepository, PolicyRepository},
};
pub use service::treasury_service::{FinancialComplianceReport, TreasuryService};
