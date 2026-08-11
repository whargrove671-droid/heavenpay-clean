// Copyright (c) 2026 HavenPay Technologies Limited

//! Standardised API error responses.
//!
//! All errors returned by the API are formatted as:
//!
//! ```json
//! {
//!   "error": {
//!     "code": "INVALID_REQUEST",
//!     "message": "Human-readable explanation"
//!   },
//!   "request_id": "optional-correlation-id"
//! }
//! ```
//!
//! Internal details (stack traces, SQL errors) are **never** exposed to
//! clients. They are logged server-side with the correlated request ID.

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use havenpay_common::ErrorCode;
use serde::Serialize;

/// API-layer error that converts into an HTTP response.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("{message}")]
    Client { code: ErrorCode, message: String },

    #[error("internal error")]
    Internal {
        #[source]
        source: anyhow::Error,
    },
}

/// Wire format for error responses.
#[derive(Debug, Serialize)]
struct ErrorResponse {
    error: ErrorBody,
    #[serde(skip_serializing_if = "Option::is_none")]
    request_id: Option<String>,
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    code: ErrorCode,
    message: String,
}

impl ApiError {
    /// Create a client-facing error with a specific code and message.
    pub fn client(code: ErrorCode, message: impl Into<String>) -> Self {
        Self::Client {
            code,
            message: message.into(),
        }
    }

    /// Wrap an internal error. The message is logged but not sent to the client.
    pub fn internal(source: impl Into<anyhow::Error>) -> Self {
        Self::Internal {
            source: source.into(),
        }
    }

    /// Convenience: 404 Not Found.
    #[allow(dead_code)]
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::client(ErrorCode::NotFound, message)
    }

    /// Convenience: 400 Invalid Request.
    pub fn invalid_request(message: impl Into<String>) -> Self {
        Self::client(ErrorCode::InvalidRequest, message)
    }

    /// Convenience: 503 Service Unavailable.
    pub fn service_unavailable(message: impl Into<String>) -> Self {
        Self::client(ErrorCode::ServiceUnavailable, message)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code, message) = match &self {
            ApiError::Client { code, message } => {
                let status = StatusCode::from_u16(code.http_status())
                    .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
                (status, *code, message.clone())
            }

            ApiError::Internal { source } => {
                // Log the full error chain server-side; return opaque message to client.
                tracing::error!(error = %source, "internal server error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ErrorCode::InternalError,
                    "An unexpected error occurred".to_string(),
                )
            }
        };

        let body = ErrorResponse {
            error: ErrorBody { code, message },
            request_id: None, // Populated by middleware in a future enhancement
        };

        (status, Json(body)).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;

    #[tokio::test]
    async fn client_error_serialises_correctly() {
        let err = ApiError::invalid_request("name is required");
        let response = err.into_response();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();

        assert_eq!(json["error"]["code"], "INVALID_REQUEST");
        assert_eq!(json["error"]["message"], "name is required");
    }

    #[tokio::test]
    async fn internal_error_hides_details() {
        let err = ApiError::internal(anyhow::anyhow!("db connection refused on port 5432"));
        let response = err.into_response();

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);

        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();

        assert_eq!(json["error"]["code"], "INTERNAL_ERROR");
        // Must NOT contain the actual error details
        let msg = json["error"]["message"].as_str().unwrap();
        assert!(!msg.contains("5432"));
        assert!(!msg.contains("connection refused"));
    }

    #[tokio::test]
    async fn not_found_error() {
        let err = ApiError::not_found("user not found");
        let response = err.into_response();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
