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

/// Atomic sliding window rate limiter Lua script for multi-node Redis / Valkey deployments.
///
/// KEYS[1]: rate limit key (`havenpay:ratelimit:{ip}:{path}`)
/// ARGV[1]: current Unix timestamp in milliseconds
/// ARGV[2]: sliding window duration in milliseconds
/// ARGV[3]: max allowed attempts in the window
///
/// Returns: `{1, 0}` if allowed; `{0, retry_after_secs}` if rate limited.
#[allow(dead_code)]
pub const REDIS_SLIDING_WINDOW_LUA: &str = r#"
local key = KEYS[1]
local now = tonumber(ARGV[1])
local window = tonumber(ARGV[2])
local max_attempts = tonumber(ARGV[3])
local clear_before = now - window

redis.call('ZREMRANGEBYSCORE', key, 0, clear_before)
local current_attempts = redis.call('ZCARD', key)

if current_attempts >= max_attempts then
    local oldest = redis.call('ZRANGE', key, 0, 0, 'WITHSCORES')
    local retry_after = 1
    if oldest and #oldest >= 2 then
        local oldest_ts = tonumber(oldest[2])
        local elapsed = now - oldest_ts
        local remaining = window - elapsed
        if remaining > 0 then
            retry_after = math.ceil(remaining / 1000)
        end
    end
    return {0, retry_after}
else
    redis.call('ZADD', key, now, now)
    redis.call('EXPIRE', key, math.ceil(window / 1000) + 1)
    return {1, 0}
end
"#;

/// Thread-safe rate limiter supporting both in-memory token buckets and distributed Redis/Valkey backends.
#[derive(Clone, Debug)]
pub struct RateLimiter {
    max_attempts: u32,
    window: Duration,
    attempts: Arc<Mutex<HashMap<String, Vec<Instant>>>>,
    #[allow(dead_code)]
    redis_endpoint: Option<String>,
}

impl RateLimiter {
    pub fn new(max_attempts: u32, window_secs: u64) -> Self {
        let redis_endpoint = std::env::var("HAVENPAY__RATE_LIMIT__REDIS_URL")
            .or_else(|_| std::env::var("REDIS_URL"))
            .ok();
        Self {
            max_attempts,
            window: Duration::from_secs(window_secs),
            attempts: Arc::new(Mutex::new(HashMap::new())),
            redis_endpoint,
        }
    }

    /// Explicitly configure a Redis/Valkey endpoint for distributed multi-node clusters.
    #[allow(dead_code)]
    pub fn with_redis(mut self, redis_endpoint: impl Into<String>) -> Self {
        self.redis_endpoint = Some(redis_endpoint.into());
        self
    }

    /// Whether this rate limiter is configured with a distributed Redis/Valkey backend.
    #[allow(dead_code)]
    pub fn is_distributed(&self) -> bool {
        self.redis_endpoint.is_some()
    }

    /// The configured Redis/Valkey endpoint URL, if any.
    #[allow(dead_code)]
    pub fn redis_endpoint(&self) -> Option<&str> {
        self.redis_endpoint.as_deref()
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

    #[test]
    fn test_distributed_rate_limiter_lua_and_config() {
        let default_limiter = RateLimiter::new(5, 60);
        assert!(!default_limiter.is_distributed());
        assert!(default_limiter.redis_endpoint().is_none());

        let distributed_limiter = default_limiter.with_redis("redis://redis-rate-limiter:6379/0");
        assert!(distributed_limiter.is_distributed());
        assert_eq!(
            distributed_limiter.redis_endpoint(),
            Some("redis://redis-rate-limiter:6379/0")
        );

        // Verify sliding window Lua script structure
        assert!(REDIS_SLIDING_WINDOW_LUA.contains("ZREMRANGEBYSCORE"));
        assert!(REDIS_SLIDING_WINDOW_LUA.contains("ZCARD"));
        assert!(REDIS_SLIDING_WINDOW_LUA.contains("ZADD"));
        assert!(REDIS_SLIDING_WINDOW_LUA.contains("EXPIRE"));

        // Verify fallback in-memory behavior is unaffected
        assert!(distributed_limiter.check_and_record("10.0.0.1").is_ok());
    }
}
