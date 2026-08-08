//! Security Headers Middleware for Axum API.
//!
//! Enforces HTTP security headers across all API responses:
//! - Content-Security-Policy (CSP)
//! - Strict-Transport-Security (HSTS)
//! - X-Content-Type-Options (nosniff)
//! - X-Frame-Options (DENY)
//! - Referrer-Policy
//! - Permissions-Policy

use axum::{
    body::Body,
    http::{header, Request, Response},
    middleware::Next,
};

/// Axum middleware attaching production security headers to HTTP responses.
pub async fn security_headers_middleware(request: Request<Body>, next: Next) -> Response<Body> {
    let is_https = request
        .headers()
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.eq_ignore_ascii_case("https"))
        .unwrap_or(false);

    let mut response = next.run(request).await;
    let headers = response.headers_mut();

    headers.insert(
        header::HeaderName::from_static("content-security-policy"),
        header::HeaderValue::from_static(
            "default-src 'self'; frame-ancestors 'none'; object-src 'none'",
        ),
    );

    if is_https {
        headers.insert(
            header::STRICT_TRANSPORT_SECURITY,
            header::HeaderValue::from_static("max-age=63072000; includeSubDomains; preload"),
        );
    }

    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );

    headers.insert(
        header::X_FRAME_OPTIONS,
        header::HeaderValue::from_static("DENY"),
    );

    headers.insert(
        header::REFERRER_POLICY,
        header::HeaderValue::from_static("strict-origin-when-cross-origin"),
    );

    headers.insert(
        header::HeaderName::from_static("permissions-policy"),
        header::HeaderValue::from_static("geolocation=(), camera=(), microphone=(), payment=()"),
    );

    response
}
