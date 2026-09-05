// Copyright (c) 2026 HavenPay Technologies Limited

//! Rate limiting middleware for authentication and sensitive routes.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    body::Body,
    extract::State,
    http::{HeaderValue, Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use serde::Serialize;

use crate::app_state::AppState;
use havenpay_common::ErrorCode;

/// Thread-safe in-memory rate limiter state.
#[derive(Clone, Debug)]
pub struct RateLimiter {
    max_attempts: u32,
    window: Duration,
    attempts: Arc<Mutex<HashMap<String, Vec<Instant>>>>,
}

impl RateLimiter {
    pub fn new(max_attempts: u32, window_secs: u64) -> Self {
        Self {
            max_attempts,
            window: Duration::from_secs(window_secs),
            attempts: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Check if an IP key is rate-limited. Returns `Ok(())` if allowed,
    /// or `Err(retry_after_secs)` if rate limited.
    pub fn check_and_record(&self, key: &str) -> Result<(), u64> {
        let now = Instant::now();
        let mut map = self.attempts.lock().unwrap_or_else(|e| e.into_inner());

        // Memory exhaustion defense: prune empty entries when map grows
        if map.len() > 5_000 {
            let window = self.window;
            map.retain(|_, ts| {
                ts.retain(|t| now.duration_since(*t) < window);
                !ts.is_empty()
            });
            if map.len() > 10_000 {
                map.clear();
            }
        }

        let timestamps = map.entry(key.to_string()).or_default();

        // Retain timestamps within window
        let window = self.window;
        timestamps.retain(|t| now.duration_since(*t) < window);

        if timestamps.len() >= self.max_attempts as usize {
            let oldest = timestamps.first().cloned().unwrap_or(now);
            let elapsed = now.duration_since(oldest);
            let retry_after = window.saturating_sub(elapsed).as_secs().max(1);
            Err(retry_after)
        } else {
            timestamps.push(now);
            Ok(())
        }
    }
}

/// Rate limiting middleware function.
///
/// Client IP resolution: prefers the actual TCP peer address via
/// `ConnectInfo<SocketAddr>` to prevent spoofing. Falls back to
/// sanitized `X-Forwarded-For` / `X-Real-Ip` headers only when `ConnectInfo` is
/// unavailable (e.g., unit tests).
pub async fn rate_limit_middleware(
    State(state): State<AppState>,
    request: Request<Body>,
    next: Next,
) -> Response {
    // Prefer the TCP-level peer address (not spoofable).
    let client_ip = request
        .extensions()
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .map(|ci| ci.0.ip().to_string())
        .unwrap_or_else(|| {
            // Fallback for environments without ConnectInfo.
            let raw_header = request
                .headers()
                .get("x-forwarded-for")
                .or_else(|| request.headers().get("x-real-ip"))
                .and_then(|v| v.to_str().ok());

            if let Some(header_val) = raw_header {
                let first_ip = header_val.split(',').next().unwrap_or("").trim();
                if first_ip.parse::<std::net::IpAddr>().is_ok() {
                    return first_ip.to_string();
                }
            }
            "127.0.0.1".to_string()
        });

    let path = request.uri().path().to_string();
    let rate_key = format!("{}:{}", path, client_ip);

    let rate_limiter = state.rate_limiter();

    match rate_limiter.check_and_record(&rate_key) {
        Ok(()) => next.run(request).await,
        Err(retry_after) => {
            #[derive(Serialize)]
            struct Body {
                error: ErrorBody,
            }
            #[derive(Serialize)]
            struct ErrorBody {
                code: ErrorCode,
                message: String,
            }

            let mut response = (
                StatusCode::TOO_MANY_REQUESTS,
                Json(Body {
                    error: ErrorBody {
                        code: ErrorCode::RateLimited,
                        message: format!(
                            "Too many requests. Rate limit exceeded. Try again in {retry_after} seconds."
                        ),
                    },
                }),
            )
                .into_response();

            response.headers_mut().insert(
                axum::http::header::RETRY_AFTER,
                HeaderValue::from_str(&retry_after.to_string())
                    .unwrap_or_else(|_| HeaderValue::from_static("60")),
            );

            response
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limiter_allows_up_to_max_attempts() {
        let limiter = RateLimiter::new(3, 60);

        assert!(limiter.check_and_record("127.0.0.1").is_ok());
        assert!(limiter.check_and_record("127.0.0.1").is_ok());
        assert!(limiter.check_and_record("127.0.0.1").is_ok());
        assert!(limiter.check_and_record("127.0.0.1").is_err());
    }

    #[test]
    fn rate_limiter_tracks_keys_separately() {
        let limiter = RateLimiter::new(2, 60);

        assert!(limiter.check_and_record("127.0.0.1").is_ok());
        assert!(limiter.check_and_record("127.0.0.1").is_ok());
        assert!(limiter.check_and_record("127.0.0.1").is_err());

        assert!(limiter.check_and_record("192.168.1.1").is_ok());
    }
}
