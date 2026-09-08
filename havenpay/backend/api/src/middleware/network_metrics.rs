// Copyright (c) 2026 HavenPay Technologies Limited

//! Network metrics collector, tracker, and Axum middleware.
//!
//! Tracks ingress network traffic, in-flight connections, HTTP status codes,
//! round-trip latencies, and provides standard Prometheus exposition format.

use std::{
    sync::atomic::{AtomicI64, AtomicU64, Ordering},
    time::{Duration, Instant},
};

use axum::{
    extract::{Request, State},
    middleware::Next,
    response::Response,
};
use serde::Serialize;

use crate::app_state::AppState;
use havenpay_payments::NodeInfo;

/// Atomic, thread-safe network metrics accumulator.
#[derive(Debug)]
pub struct NetworkMetricsTracker {
    total_requests: AtomicU64,
    active_requests: AtomicI64,
    status_2xx: AtomicU64,
    status_3xx: AtomicU64,
    status_4xx: AtomicU64,
    status_5xx: AtomicU64,
    total_duration_micros: AtomicU64,
    total_bytes_received: AtomicU64,
    total_bytes_sent: AtomicU64,
    started_at: Instant,
}

impl Default for NetworkMetricsTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl NetworkMetricsTracker {
    /// Create a new network metrics tracker initialized to zero.
    pub fn new() -> Self {
        Self {
            total_requests: AtomicU64::new(0),
            active_requests: AtomicI64::new(0),
            status_2xx: AtomicU64::new(0),
            status_3xx: AtomicU64::new(0),
            status_4xx: AtomicU64::new(0),
            status_5xx: AtomicU64::new(0),
            total_duration_micros: AtomicU64::new(0),
            total_bytes_received: AtomicU64::new(0),
            total_bytes_sent: AtomicU64::new(0),
            started_at: Instant::now(),
        }
    }

    /// Record the arrival of an ingress request.
    pub fn record_start(&self) {
        self.total_requests.fetch_add(1, Ordering::Relaxed);
        self.active_requests.fetch_add(1, Ordering::Relaxed);
    }

    /// Record request completion and latency.
    pub fn record_completion(
        &self,
        status: u16,
        duration: Duration,
        bytes_in: u64,
        bytes_out: u64,
    ) {
        self.active_requests.fetch_sub(1, Ordering::Relaxed);
        self.total_duration_micros
            .fetch_add(duration.as_micros() as u64, Ordering::Relaxed);
        self.total_bytes_received
            .fetch_add(bytes_in, Ordering::Relaxed);
        self.total_bytes_sent
            .fetch_add(bytes_out, Ordering::Relaxed);

        match status {
            200..=299 => {
                self.status_2xx.fetch_add(1, Ordering::Relaxed);
            }
            300..=399 => {
                self.status_3xx.fetch_add(1, Ordering::Relaxed);
            }
            400..=499 => {
                self.status_4xx.fetch_add(1, Ordering::Relaxed);
            }
            500..=599 => {
                self.status_5xx.fetch_add(1, Ordering::Relaxed);
            }
            _ => {}
        }
    }

    /// Snapshot the current traffic metrics.
    pub fn snapshot(&self) -> NetworkMetricsSnapshot {
        let total = self.total_requests.load(Ordering::Relaxed);
        let duration_micros = self.total_duration_micros.load(Ordering::Relaxed);
        let avg_latency_ms = if total > 0 {
            (duration_micros as f64 / total as f64) / 1000.0
        } else {
            0.0
        };

        let uptime_secs = self.started_at.elapsed().as_secs();

        NetworkMetricsSnapshot {
            total_requests: total,
            active_requests: self.active_requests.load(Ordering::Relaxed).max(0) as u64,
            status_2xx: self.status_2xx.load(Ordering::Relaxed),
            status_3xx: self.status_3xx.load(Ordering::Relaxed),
            status_4xx: self.status_4xx.load(Ordering::Relaxed),
            status_5xx: self.status_5xx.load(Ordering::Relaxed),
            avg_latency_ms: (avg_latency_ms * 100.0).round() / 100.0,
            total_bytes_received: self.total_bytes_received.load(Ordering::Relaxed),
            total_bytes_sent: self.total_bytes_sent.load(Ordering::Relaxed),
            uptime_seconds: uptime_secs,
        }
    }

    /// Render metrics into Prometheus exposition plain text format.
    pub fn to_prometheus(
        &self,
        node_info: Option<&NodeInfo>,
        db_ping_ms: Option<u64>,
        provider_ping_ms: Option<u64>,
    ) -> String {
        let snap = self.snapshot();
        let mut out = String::with_capacity(1024);

        out.push_str("# HELP havenpay_http_requests_total Total HTTP requests received\n");
        out.push_str("# TYPE havenpay_http_requests_total counter\n");
        out.push_str(&format!(
            "havenpay_http_requests_total{{status=\"2xx\"}} {}\n",
            snap.status_2xx
        ));
        out.push_str(&format!(
            "havenpay_http_requests_total{{status=\"3xx\"}} {}\n",
            snap.status_3xx
        ));
        out.push_str(&format!(
            "havenpay_http_requests_total{{status=\"4xx\"}} {}\n",
            snap.status_4xx
        ));
        out.push_str(&format!(
            "havenpay_http_requests_total{{status=\"5xx\"}} {}\n",
            snap.status_5xx
        ));

        out.push_str(
            "# HELP havenpay_http_requests_active Current in-flight HTTP requests\n",
        );
        out.push_str("# TYPE havenpay_http_requests_active gauge\n");
        out.push_str(&format!(
            "havenpay_http_requests_active {}\n",
            snap.active_requests
        ));

        out.push_str(
            "# HELP havenpay_http_request_duration_ms_average Average HTTP latency in milliseconds\n",
        );
        out.push_str("# TYPE havenpay_http_request_duration_ms_average gauge\n");
        out.push_str(&format!(
            "havenpay_http_request_duration_ms_average {}\n",
            snap.avg_latency_ms
        ));

        out.push_str(
            "# HELP havenpay_network_bytes_received_total Ingress network payload bytes\n",
        );
        out.push_str("# TYPE havenpay_network_bytes_received_total counter\n");
        out.push_str(&format!(
            "havenpay_network_bytes_received_total {}\n",
            snap.total_bytes_received
        ));

        out.push_str(
            "# HELP havenpay_network_bytes_sent_total Egress network payload bytes\n",
        );
        out.push_str("# TYPE havenpay_network_bytes_sent_total counter\n");
        out.push_str(&format!(
            "havenpay_network_bytes_sent_total {}\n",
            snap.total_bytes_sent
        ));

        if let Some(db_latency) = db_ping_ms {
            out.push_str(
                "# HELP havenpay_database_ping_ms Database round-trip ping latency in milliseconds\n",
            );
            out.push_str("# TYPE havenpay_database_ping_ms gauge\n");
            out.push_str(&format!("havenpay_database_ping_ms {}\n", db_latency));
        }

        if let Some(p_latency) = provider_ping_ms {
            out.push_str(
                "# HELP havenpay_provider_ping_ms Lightning Network provider ping latency in milliseconds\n",
            );
            out.push_str("# TYPE havenpay_provider_ping_ms gauge\n");
            out.push_str(&format!("havenpay_provider_ping_ms {}\n", p_latency));
        }

        if let Some(node) = node_info {
            out.push_str(
                "# HELP havenpay_network_node_block_height Current block height reported by Lightning node\n",
            );
            out.push_str("# TYPE havenpay_network_node_block_height gauge\n");
            out.push_str(&format!(
                "havenpay_network_node_block_height {}\n",
                node.block_height
            ));

            out.push_str(
                "# HELP havenpay_network_channels_active Active Lightning Network payment channels\n",
            );
            out.push_str("# TYPE havenpay_network_channels_active gauge\n");
            out.push_str(&format!(
                "havenpay_network_channels_active {}\n",
                node.num_channels
            ));
        }

        out
    }
}

/// Snapshot of network metrics for API responses.
#[derive(Debug, Clone, Serialize)]
pub struct NetworkMetricsSnapshot {
    pub total_requests: u64,
    pub active_requests: u64,
    pub status_2xx: u64,
    pub status_3xx: u64,
    pub status_4xx: u64,
    pub status_5xx: u64,
    pub avg_latency_ms: f64,
    pub total_bytes_received: u64,
    pub total_bytes_sent: u64,
    pub uptime_seconds: u64,
}

/// Axum middleware that captures network traffic metrics for every inbound request.
pub async fn network_metrics_middleware(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let bytes_in = request
        .headers()
        .get(axum::http::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);

    let tracker = state.network_metrics();
    tracker.record_start();

    let start = Instant::now();
    let response = next.run(request).await;
    let elapsed = start.elapsed();

    let status = response.status().as_u16();
    let bytes_out = response
        .headers()
        .get(axum::http::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);

    tracker.record_completion(status, elapsed, bytes_in, bytes_out);

    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_network_metrics_tracker_increments_and_snapshot() {
        let tracker = NetworkMetricsTracker::new();
        tracker.record_start();
        assert_eq!(tracker.snapshot().active_requests, 1);
        assert_eq!(tracker.snapshot().total_requests, 1);

        tracker.record_completion(200, Duration::from_millis(50), 120, 240);
        let snap = tracker.snapshot();
        assert_eq!(snap.active_requests, 0);
        assert_eq!(snap.status_2xx, 1);
        assert_eq!(snap.status_4xx, 0);
        assert_eq!(snap.total_bytes_received, 120);
        assert_eq!(snap.total_bytes_sent, 240);
        assert!(snap.avg_latency_ms >= 49.0);
    }

    #[test]
    fn test_prometheus_formatting() {
        let tracker = NetworkMetricsTracker::new();
        tracker.record_start();
        tracker.record_completion(200, Duration::from_millis(10), 100, 200);
        tracker.record_start();
        tracker.record_completion(500, Duration::from_millis(20), 50, 100);

        let node = NodeInfo {
            node_id: "02abcd".to_string(),
            alias: "TestNode".to_string(),
            num_channels: 12,
            block_height: 860000,
        };

        let prom = tracker.to_prometheus(Some(&node), Some(5), Some(15));
        assert!(prom.contains("havenpay_http_requests_total{status=\"2xx\"} 1"));
        assert!(prom.contains("havenpay_http_requests_total{status=\"5xx\"} 1"));
        assert!(prom.contains("havenpay_database_ping_ms 5"));
        assert!(prom.contains("havenpay_provider_ping_ms 15"));
        assert!(prom.contains("havenpay_network_node_block_height 860000"));
        assert!(prom.contains("havenpay_network_channels_active 12"));
    }
}
