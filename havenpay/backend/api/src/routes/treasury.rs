// Copyright (c) 2026 HavenPay Technologies Limited

//! Treasury HTTP routes — fee policies, multi-sig approvals, compliance reporting.

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Json, Router,
};
use uuid::Uuid;

use crate::{
    app_state::AppState,
    errors::ApiError,
    middleware::{auth::auth_middleware, rbac::RequireAdmin},
};
use havenpay_treasury::{
    ApprovalRequest, ApprovalRequestId, FinancialComplianceReport, PolicyRule,
};

/// Build the treasury router.
pub fn router() -> Router<AppState> {
    let public_routes = Router::new().route("/v1/treasury/policies", get(list_policies));

    let admin_routes = Router::new()
        .route("/v1/treasury/approvals", get(list_pending_approvals))
        .route("/v1/treasury/reports/financial", get(get_financial_report));

    let mutating_admin_routes = Router::new()
        .route("/v1/treasury/approvals/:id/approve", post(approve_request))
        .route_layer(axum::middleware::from_fn(
            crate::middleware::idempotency::idempotency_middleware,
        ));

    let protected_admin = admin_routes
        .merge(mutating_admin_routes)
        .route_layer(axum::middleware::from_fn(auth_middleware));

    public_routes.merge(protected_admin)
}

// Handlers

async fn list_policies(State(state): State<AppState>) -> Result<Json<Vec<PolicyRule>>, ApiError> {
    let policies = state
        .treasury_service()?
        .list_policies()
        .await
        .map_err(ApiError::internal)?;

    Ok(Json(policies))
}

async fn list_pending_approvals(
    _admin: RequireAdmin,
    State(state): State<AppState>,
) -> Result<Json<Vec<ApprovalRequest>>, ApiError> {
    let approvals = state
        .treasury_service()?
        .list_pending_approvals()
        .await
        .map_err(ApiError::internal)?;

    Ok(Json(approvals))
}

async fn approve_request(
    _admin: RequireAdmin,
    State(state): State<AppState>,
    Extension(current_user): Extension<crate::middleware::auth::CurrentUser>,
    Path(id_str): Path<String>,
) -> Result<Json<ApprovalRequest>, ApiError> {
    let id = id_str
        .parse::<Uuid>()
        .map_err(|_| ApiError::invalid_request("invalid approval request UUID"))?;

    let updated = state
        .treasury_service()?
        .approve_request(ApprovalRequestId(id), current_user.user_id.0)
        .await
        .map_err(ApiError::internal)?;

    Ok(Json(updated))
}

async fn get_financial_report(
    _admin: RequireAdmin,
    State(state): State<AppState>,
) -> Result<Json<FinancialComplianceReport>, ApiError> {
    let report = state
        .treasury_service()?
        .generate_compliance_report()
        .await
        .map_err(ApiError::internal)?;

    Ok(Json(report))
}
