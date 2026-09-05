// Copyright (c) 2026 HavenPay Technologies Limited

//! Request ID middleware.
//!
//! If the incoming request carries an `X-Request-Id` header, that value is
//! reused; otherwise a new UUIDv4 is generated. The ID is:
//!
//! - Injected into the current `tracing` span so all log lines correlate.
//! - Returned in the response `X-Request-Id` header.

use axum::{extract::Request, http::HeaderValue, middleware::Next, response::Response};
use uuid::Uuid;

/// Header name used for request correlation.
pub const REQUEST_ID_HEADER: &str = "x-request-id";

/// Middleware that propagates or generates a request ID.
pub async fn request_id_middleware(mut request: Request, next: Next) -> Response {
    // Reuse the caller's ID if present, otherwise mint a new one.
    let request_id = request
        .headers()
        .get(REQUEST_ID_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(String::from)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    // Store in request extensions so handlers can read it.
    request
        .extensions_mut()
        .insert(RequestId(request_id.clone()));

    // Insert a tracing span field and instrument the downstream pipeline.
    use tracing::Instrument;
    let span = tracing::info_span!("request", request_id = %request_id);
    let mut response = next.run(request).instrument(span).await;

    // Echo the request ID back.
    if let Ok(val) = HeaderValue::from_str(&request_id) {
        response.headers_mut().insert(REQUEST_ID_HEADER, val);
    }

    response
}

/// Typed wrapper for the request ID stored in request extensions.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct RequestId(pub String);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_id_header_name_is_lowercase() {
        assert_eq!(REQUEST_ID_HEADER, "x-request-id");
    }

    #[test]
    fn request_id_wrapper_debug() {
        let id = RequestId("abc-123".to_string());
        let debug = format!("{:?}", id);
        assert!(debug.contains("abc-123"));
    }
}
