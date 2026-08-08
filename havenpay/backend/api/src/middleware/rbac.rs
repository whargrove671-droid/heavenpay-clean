//! Role-based access control (RBAC) middleware / extractor.

use async_trait::async_trait;
use axum::{
    extract::FromRequestParts,
    http::{request::Parts, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Serialize;

use crate::middleware::auth::CurrentUser;
use havenpay_common::ErrorCode;
use havenpay_identity::domain::role::Role;

/// Extractor to enforce Admin role requirements on handlers.
pub struct RequireAdmin;

#[async_trait]
impl<S> FromRequestParts<S> for RequireAdmin
where
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let current_user = parts
            .extensions
            .get::<CurrentUser>()
            .ok_or_else(|| forbidden("missing authentication context"))?;

        if current_user.roles.contains(&Role::Admin) {
            Ok(RequireAdmin)
        } else {
            Err(forbidden("insufficient permissions: requires admin role"))
        }
    }
}

/// Helper function to build a 403 Forbidden response.
fn forbidden(message: &str) -> Response {
    #[derive(Serialize)]
    struct Body {
        error: ErrorBody,
    }
    #[derive(Serialize)]
    struct ErrorBody {
        code: ErrorCode,
        message: String,
    }

    (
        StatusCode::FORBIDDEN,
        Json(Body {
            error: ErrorBody {
                code: ErrorCode::Forbidden,
                message: message.to_string(),
            },
        }),
    )
        .into_response()
}
