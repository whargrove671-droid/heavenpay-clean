// Copyright (c) 2026 HavenPay Technologies Limited

//! Health, readiness, liveness, and version endpoints.
//!
//! | Endpoint   | Purpose                                        | Consumer        |
//! |------------|------------------------------------------------|-----------------|
//! | `GET /`    | Human-friendly service identification           | Developers      |
//! | `/health`  | Comprehensive health (DB pool, connectivity)    | Monitoring      |
//! | `/ready`   | Readiness for traffic (DB reachable)            | Load balancer   |
//! | `/live`    | Liveness (process is running)                   | Kubernetes      |
//! | `/version` | Build metadata                                  | Ops / debugging |

use axum::{extract::State, http::StatusCode, response::IntoResponse, routing::get, Json, Router};
use serde::Serialize;

use crate::app_state::AppState;

/// Build the health-check router.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(root))
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/live", get(live))
        .route("/version", get(version))
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

/// `GET /` — service name and version.
async fn root(State(state): State<AppState>) -> Json<RootResponse> {
    Json(RootResponse {
        service: "havenpay-api".to_string(),
        version: state.version().to_string(),
        status: "running".to_string(),
    })
}

/// `GET /health` — comprehensive health including database and Lightning Network connectivity.
async fn health(State(state): State<AppState>) -> impl IntoResponse {
    let db_healthy = sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(state.db())
        .await
        .is_ok();

    let pool = state.db();
    let pool_size = pool.size();
    let pool_idle = pool.num_idle();

    let ln_info = if let Ok(payments) = state.payments_service() {
        payments.get_node_info().await.ok()
    } else {
        None
    };
    let ln_healthy = ln_info.is_some();

    let overall = if db_healthy && ln_healthy {
        "healthy"
    } else if db_healthy {
        "degraded"
    } else {
        "unhealthy"
    };

    let status = if db_healthy {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };

    let body = HealthResponse {
        status: overall.to_string(),
        checks: HealthChecks {
            database: ComponentHealth {
                status: if db_healthy { "up" } else { "down" }.to_string(),
                details: Some(DatabaseDetails {
                    pool_size,
                    pool_idle: pool_idle as u32,
                }),
            },
            lightning_network: ComponentHealth {
                status: if ln_healthy { "up" } else { "down" }.to_string(),
                details: Some(LightningDetails {
                    provider: state.config().lightning.provider.clone(),
                    node_id: ln_info.as_ref().map(|n| n.node_id.clone()),
                    alias: ln_info.as_ref().map(|n| n.alias.clone()),
                    num_channels: ln_info.as_ref().map(|n| n.num_channels),
                    block_height: ln_info.as_ref().map(|n| n.block_height),
                }),
            },
        },
    };

    (status, Json(body))
}

/// `GET /ready` — can the service accept traffic?
async fn ready(State(state): State<AppState>) -> impl IntoResponse {
    let db_ok = sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(state.db())
        .await
        .is_ok();

    if db_ok {
        (StatusCode::OK, Json(ReadyResponse { ready: true }))
    } else {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ReadyResponse { ready: false }),
        )
    }
}

/// `GET /live` — is the process alive? Always returns 200.
async fn live() -> Json<LiveResponse> {
    Json(LiveResponse { alive: true })
}

/// `GET /version` — build metadata.
async fn version(State(state): State<AppState>) -> Json<VersionResponse> {
    Json(VersionResponse {
        version: state.version().to_string(),
        sha: state.build_sha().to_string(),
    })
}

// ---------------------------------------------------------------------------
// Response types
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
struct RootResponse {
    service: String,
    version: String,
    status: String,
}

#[derive(Debug, Serialize)]
struct HealthResponse {
    status: String,
    checks: HealthChecks,
}

#[derive(Debug, Serialize)]
struct HealthChecks {
    database: ComponentHealth<DatabaseDetails>,
    lightning_network: ComponentHealth<LightningDetails>,
}

#[derive(Debug, Serialize)]
struct ComponentHealth<T> {
    status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    details: Option<T>,
}

#[derive(Debug, Serialize)]
struct DatabaseDetails {
    pool_size: u32,
    pool_idle: u32,
}

#[derive(Debug, Serialize)]
struct LightningDetails {
    provider: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    node_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    alias: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    num_channels: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    block_height: Option<u32>,
}

#[derive(Debug, Serialize)]
struct ReadyResponse {
    ready: bool,
}

#[derive(Debug, Serialize)]
struct LiveResponse {
    alive: bool,
}

#[derive(Debug, Serialize)]
struct VersionResponse {
    version: String,
    sha: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn live_always_returns_alive() {
        let Json(response) = live().await;
        assert!(response.alive);
    }

    #[test]
    fn root_response_serialises() {
        let resp = RootResponse {
            service: "havenpay-api".to_string(),
            version: "0.1.0".to_string(),
            status: "running".to_string(),
        };
        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("havenpay-api"));
    }

    #[test]
    fn health_response_serialises() {
        let resp = HealthResponse {
            status: "healthy".to_string(),
            checks: HealthChecks {
                database: ComponentHealth {
                    status: "up".to_string(),
                    details: Some(DatabaseDetails {
                        pool_size: 10,
                        pool_idle: 8,
                    }),
                },
                lightning_network: ComponentHealth {
                    status: "up".to_string(),
                    details: Some(LightningDetails {
                        provider: "alby_hub".to_string(),
                        node_id: Some("02mock".to_string()),
                        alias: Some("HavenPay-Node".to_string()),
                        num_channels: Some(10),
                        block_height: Some(850000),
                    }),
                },
            },
        };
        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("healthy"));
        assert!(json.contains("pool_size"));
        assert!(json.contains("lightning_network"));
        assert!(json.contains("HavenPay-Node"));
    }

    #[test]
    fn version_response_serialises() {
        let resp = VersionResponse {
            version: "0.1.0".to_string(),
            sha: "abc123".to_string(),
        };
        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("abc123"));
    }
}
