// Copyright (c) 2026 HavenPay Technologies Limited

//! Role-based access control (RBAC) middleware / extractor.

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

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Request;
    use havenpay_identity::domain::{session::SessionId, user::UserId};

    #[tokio::test]
    async fn test_require_admin_extractor() {
        let (mut parts, _) = Request::builder().body(()).unwrap().into_parts();

        // Missing extension
        assert!(RequireAdmin::from_request_parts(&mut parts, &())
            .await
            .is_err());

        // User role (not admin)
        parts.extensions.insert(CurrentUser {
            user_id: UserId(uuid::Uuid::new_v4()),
            session_id: SessionId(uuid::Uuid::new_v4()),
            roles: vec![Role::User],
        });
        assert!(RequireAdmin::from_request_parts(&mut parts, &())
            .await
            .is_err());

        // Admin role
        parts.extensions.insert(CurrentUser {
            user_id: UserId(uuid::Uuid::new_v4()),
            session_id: SessionId(uuid::Uuid::new_v4()),
            roles: vec![Role::Admin],
        });
        assert!(RequireAdmin::from_request_parts(&mut parts, &())
            .await
            .is_ok());
    }

    #[test]
    fn test_forbidden_response() {
        let resp = forbidden("Access denied");
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    }
}
