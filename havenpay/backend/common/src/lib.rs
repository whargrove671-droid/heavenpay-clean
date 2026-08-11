// Copyright (c) 2026 HavenPay Technologies Limited

//! # HavenPay Common
//!
//! Shared types, error codes, and utilities used across HavenPay backend services.
//! This crate provides a stable contract for standardised error responses and
//! common domain primitives.

pub mod event_bus;
pub mod events;
pub mod idempotency;
pub mod outbox;
pub mod outbox_publisher;
pub mod repository;
pub mod telemetry;

use serde::{Deserialize, Serialize};
use std::fmt;

/// Standardised API error codes.
///
/// These codes appear in every error response body and give clients a
/// machine-readable classification independent of HTTP status codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// The request was malformed or contained invalid parameters.
    InvalidRequest,
    /// Authentication is required but was not provided or is invalid.
    Unauthorized,
    /// The authenticated principal lacks permission for this action.
    Forbidden,
    /// The requested resource does not exist.
    NotFound,
    /// The request conflicts with the current state of the resource.
    Conflict,
    /// The request rate limit has been exceeded.
    RateLimited,
    /// An unexpected internal error occurred.
    InternalError,
    /// A required downstream service is unavailable.
    ServiceUnavailable,
    /// Account balance is insufficient to process the payment or withdrawal.
    InsufficientFunds,
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRequest => write!(f, "INVALID_REQUEST"),
            Self::Unauthorized => write!(f, "UNAUTHORIZED"),
            Self::Forbidden => write!(f, "FORBIDDEN"),
            Self::NotFound => write!(f, "NOT_FOUND"),
            Self::Conflict => write!(f, "CONFLICT"),
            Self::RateLimited => write!(f, "RATE_LIMITED"),
            Self::InternalError => write!(f, "INTERNAL_ERROR"),
            Self::ServiceUnavailable => write!(f, "SERVICE_UNAVAILABLE"),
            Self::InsufficientFunds => write!(f, "INSUFFICIENT_FUNDS"),
        }
    }
}

impl ErrorCode {
    /// Returns the recommended HTTP status code for this error code.
    pub fn http_status(&self) -> u16 {
        match self {
            Self::InvalidRequest => 400,
            Self::Unauthorized => 401,
            Self::Forbidden => 403,
            Self::NotFound => 404,
            Self::Conflict => 409,
            Self::RateLimited => 429,
            Self::InternalError => 500,
            Self::ServiceUnavailable => 503,
            Self::InsufficientFunds => 400,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_code_display() {
        assert_eq!(ErrorCode::InvalidRequest.to_string(), "INVALID_REQUEST");
        assert_eq!(ErrorCode::InternalError.to_string(), "INTERNAL_ERROR");
        assert_eq!(ErrorCode::RateLimited.to_string(), "RATE_LIMITED");
    }

    #[test]
    fn error_code_http_status_mapping() {
        assert_eq!(ErrorCode::InvalidRequest.http_status(), 400);
        assert_eq!(ErrorCode::Unauthorized.http_status(), 401);
        assert_eq!(ErrorCode::Forbidden.http_status(), 403);
        assert_eq!(ErrorCode::NotFound.http_status(), 404);
        assert_eq!(ErrorCode::Conflict.http_status(), 409);
        assert_eq!(ErrorCode::RateLimited.http_status(), 429);
        assert_eq!(ErrorCode::InternalError.http_status(), 500);
        assert_eq!(ErrorCode::ServiceUnavailable.http_status(), 503);
    }

    #[test]
    fn error_code_serialises_screaming_snake() {
        let json = serde_json::to_string(&ErrorCode::InvalidRequest).unwrap();
        assert_eq!(json, r#""INVALID_REQUEST""#);

        let json = serde_json::to_string(&ErrorCode::ServiceUnavailable).unwrap();
        assert_eq!(json, r#""SERVICE_UNAVAILABLE""#);
    }

    #[test]
    fn error_code_deserialises_screaming_snake() {
        let code: ErrorCode = serde_json::from_str(r#""INTERNAL_ERROR""#).unwrap();
        assert_eq!(code, ErrorCode::InternalError);
    }
}
