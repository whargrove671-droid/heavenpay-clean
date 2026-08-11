// Copyright (c) 2026 HavenPay Technologies Limited

//! Request/response logging middleware.
//!
//! Logs every request and its corresponding response as a structured JSON
//! event containing method, path, status code, and latency. The log line is
//! correlated with the request ID injected by the request ID middleware.

use axum::{extract::Request, middleware::Next, response::Response};
use std::time::Instant;

/// Middleware that logs request method, path, response status, and latency.
pub async fn logging_middleware(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_string();
    let start = Instant::now();

    tracing::info!(
        http.method = %method,
        http.path = %path,
        "request started"
    );

    let response = next.run(request).await;

    let latency_ms = start.elapsed().as_millis();
    let status = response.status().as_u16();

    tracing::info!(
        http.method = %method,
        http.path = %path,
        http.status = status,
        latency_ms = latency_ms,
        "request completed"
    );

    response
}
