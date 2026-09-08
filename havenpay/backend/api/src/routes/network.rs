// Copyright (c) 2026 HavenPay Technologies Limited

//! Network monitoring, telemetry, and metrics endpoints.
//!
//! Provides real-time visibility into:
//! - Bitcoin Lightning Network connectivity, node health, and channel capacity
//! - Database network pool status and round-trip ping latency
//! - Ingress/egress HTTP network traffic, error rates, and request latency
//! - Standard Prometheus `/metrics` exposition format for scraping

use std::time::Instant;

use axum::{
    extract::State,
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde::Serialize;
use utoipa::ToSchema;

use crate::{app_state::AppState, middleware::network_metrics::NetworkMetricsSnapshot};
use havenpay_payments::NodeInfo;

/// Build the network monitoring router.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/v1/network/status", get(get_network_status))
        .route("/v1/network/node", get(get_network_node))
        .route("/v1/network/health", get(get_network_health))
        .route("/metrics", get(get_metrics))
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

/// `GET /v1/network/status` — comprehensive network telemetry across all payment & infrastructure rails.
#[utoipa::path(
    get,
    path = "/v1/network/status",
    responses(
        (status = 200, description = "Comprehensive network status and metrics", body = NetworkStatusResponse)
    ),
    tag = "Network"
)]
pub async fn get_network_status(State(state): State<AppState>) -> Json<NetworkStatusResponse> {
    // 1. Check Lightning Network node
    let (node_info, provider_ping_ms, lightning_status) = match state.payments_service() {
        Ok(payments) => {
            let start = Instant::now();
            match payments.get_node_info().await {
                Ok(info) => {
                    let latency = start.elapsed().as_millis() as u64;
                    (Some(info), Some(latency), "connected")
                }
                Err(err) => {
                    tracing::warn!(error = %err, "lightning provider network unreachable");
                    (None, None, "unreachable")
                }
            }
        }
        Err(_) => (None, None, "service_unavailable"),
    };

    // 2. Check Database Network Link
    let db_start = Instant::now();
    let db_healthy = sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(state.db())
        .await
        .is_ok();
    let db_ping_ms = if db_healthy {
        Some(db_start.elapsed().as_millis() as u64)
    } else {
        None
    };

    let pool = state.db();
    let db_status = DatabaseNetworkStatus {
        status: if db_healthy {
            "connected".to_string()
        } else {
            "disconnected".to_string()
        },
        pool_size: pool.size(),
        pool_idle: pool.num_idle() as u32,
        ping_latency_ms: db_ping_ms,
    };

    // 3. Traffic & ingress metrics
    let traffic = state.network_metrics().snapshot();

    let provider_name = state.config().lightning.provider.clone();

    let ln_status = LightningNetworkStatus {
        provider: provider_name,
        status: lightning_status.to_string(),
        node_id: node_info.as_ref().map(|n| n.node_id.clone()),
        alias: node_info.as_ref().map(|n| n.alias.clone()),
        block_height: node_info.as_ref().map(|n| n.block_height),
        num_channels: node_info.as_ref().map(|n| n.num_channels),
        ping_latency_ms: provider_ping_ms,
    };

    let overall_status = if db_healthy && lightning_status == "connected" {
        "healthy"
    } else if db_healthy {
        "degraded"
    } else {
        "unhealthy"
    };

    Json(NetworkStatusResponse {
        status: overall_status.to_string(),
        timestamp: chrono::Utc::now(),
        lightning_network: ln_status,
        database_network: db_status,
        traffic_metrics: traffic,
    })
}

/// `GET /v1/network/node` — dedicated Lightning Network node inspection.
#[utoipa::path(
    get,
    path = "/v1/network/node",
    responses(
        (status = 200, description = "Lightning Network node info", body = NetworkNodeResponse),
        (status = 503, description = "Lightning Network node unavailable")
    ),
    tag = "Network"
)]
pub async fn get_network_node(State(state): State<AppState>) -> impl IntoResponse {
    let provider_name = state.config().lightning.provider.clone();

    let payments = match state.payments_service() {
        Ok(p) => p,
        Err(_) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(NetworkNodeResponse {
                    provider: provider_name,
                    status: "unavailable".to_string(),
                    node: None,
                    ping_latency_ms: None,
                }),
            );
        }
    };

    let start = Instant::now();
    match payments.get_node_info().await {
        Ok(info) => {
            let latency = start.elapsed().as_millis() as u64;
            (
                StatusCode::OK,
                Json(NetworkNodeResponse {
                    provider: provider_name,
                    status: "connected".to_string(),
                    node: Some(info),
                    ping_latency_ms: Some(latency),
                }),
            )
        }
        Err(e) => {
            tracing::warn!(error = %e, "lightning node lookup failed");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(NetworkNodeResponse {
                    provider: provider_name,
                    status: "disconnected".to_string(),
                    node: None,
                    ping_latency_ms: None,
                }),
            )
        }
    }
}

/// `GET /v1/network/health` — rapid network subsystems connectivity check.
#[utoipa::path(
    get,
    path = "/v1/network/health",
    responses(
        (status = 200, description = "All network subsystems healthy", body = NetworkHealthResponse),
        (status = 503, description = "Network subsystem degraded or down", body = NetworkHealthResponse)
    ),
    tag = "Network"
)]
pub async fn get_network_health(State(state): State<AppState>) -> impl IntoResponse {
    let db_ok = sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(state.db())
        .await
        .is_ok();

    let ln_ok = if let Ok(payments) = state.payments_service() {
        payments.get_node_info().await.is_ok()
    } else {
        false
    };

    let healthy = db_ok && ln_ok;
    let status_code = if healthy {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };

    let resp = NetworkHealthResponse {
        status: if healthy {
            "healthy".to_string()
        } else if db_ok || ln_ok {
            "degraded".to_string()
        } else {
            "unhealthy".to_string()
        },
        database_network: if db_ok { "up" } else { "down" }.to_string(),
        lightning_network: if ln_ok { "up" } else { "down" }.to_string(),
    };

    (status_code, Json(resp))
}

/// `GET /metrics` — Prometheus exposition plain-text scraper endpoint.
async fn get_metrics(State(state): State<AppState>) -> Response {
    let (node_info, provider_ping_ms) = if let Ok(payments) = state.payments_service() {
        let start = Instant::now();
        if let Ok(info) = payments.get_node_info().await {
            (Some(info), Some(start.elapsed().as_millis() as u64))
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };

    let db_start = Instant::now();
    let db_ping_ms = if sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(state.db())
        .await
        .is_ok()
    {
        Some(db_start.elapsed().as_millis() as u64)
    } else {
        None
    };

    let body =
        state
            .network_metrics()
            .to_prometheus(node_info.as_ref(), db_ping_ms, provider_ping_ms);

    let mut response = body.into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8"),
    );
    response
}

// ---------------------------------------------------------------------------
// Response Types / DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, ToSchema)]
pub struct NetworkStatusResponse {
    pub status: String,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub lightning_network: LightningNetworkStatus,
    pub database_network: DatabaseNetworkStatus,
    #[schema(value_type = Object)]
    pub traffic_metrics: NetworkMetricsSnapshot,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LightningNetworkStatus {
    pub provider: String,
    pub status: String,
    pub node_id: Option<String>,
    pub alias: Option<String>,
    pub block_height: Option<u32>,
    pub num_channels: Option<u32>,
    pub ping_latency_ms: Option<u64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DatabaseNetworkStatus {
    pub status: String,
    pub pool_size: u32,
    pub pool_idle: u32,
    pub ping_latency_ms: Option<u64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NetworkNodeResponse {
    pub provider: String,
    pub status: String,
    #[schema(value_type = Option<Object>)]
    pub node: Option<NodeInfo>,
    pub ping_latency_ms: Option<u64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NetworkHealthResponse {
    pub status: String,
    pub database_network: String,
    pub lightning_network: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_network_status_response_serialization() {
        let resp = NetworkStatusResponse {
            status: "healthy".to_string(),
            timestamp: chrono::Utc::now(),
            lightning_network: LightningNetworkStatus {
                provider: "alby_hub".to_string(),
                status: "connected".to_string(),
                node_id: Some("02mocknode".to_string()),
                alias: Some("Mock-Node".to_string()),
                block_height: Some(850000),
                num_channels: Some(10),
                ping_latency_ms: Some(12),
            },
            database_network: DatabaseNetworkStatus {
                status: "connected".to_string(),
                pool_size: 5,
                pool_idle: 4,
                ping_latency_ms: Some(2),
            },
            traffic_metrics: NetworkMetricsSnapshot {
                total_requests: 100,
                active_requests: 2,
                status_2xx: 95,
                status_3xx: 0,
                status_4xx: 3,
                status_5xx: 2,
                avg_latency_ms: 15.5,
                total_bytes_received: 5000,
                total_bytes_sent: 10000,
                uptime_seconds: 3600,
            },
        };

        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("alby_hub"));
        assert!(json.contains("02mocknode"));
        assert!(json.contains("healthy"));
        assert!(json.contains("traffic_metrics"));
    }

    #[test]
    fn test_network_health_response_serialization() {
        let resp = NetworkHealthResponse {
            status: "healthy".to_string(),
            database_network: "up".to_string(),
            lightning_network: "up".to_string(),
        };

        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("\"database_network\":\"up\""));
        assert!(json.contains("\"lightning_network\":\"up\""));
    }
}
