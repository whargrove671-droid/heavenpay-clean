// Copyright (c) 2026 HavenPay Technologies Limited

//! OpenTelemetry and structured tracing subscriber setup for HavenPay.

use opentelemetry::{global, trace::TracerProvider, KeyValue};
use opentelemetry_sdk::{
    trace::{Sampler, SdkTracerProvider, Tracer},
    Resource,
};
use std::sync::OnceLock;
use tracing_subscriber::{fmt, layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

static TRACER_PROVIDER: OnceLock<SdkTracerProvider> = OnceLock::new();

/// Telemetry configuration options.
#[derive(Debug, Clone)]
pub struct TelemetryConfig {
    pub service_name: String,
    pub log_level: String,
    pub log_format: String,
    pub otel_endpoint: Option<String>,
}

impl Default for TelemetryConfig {
    fn default() -> Self {
        Self {
            service_name: "havenpay-service".to_string(),
            log_level: "info".to_string(),
            log_format: "json".to_string(),
            otel_endpoint: std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT").ok(),
        }
    }
}

/// Initialise the application tracing subscriber with JSON/formatting logs
/// and optional OpenTelemetry tracer layer.
pub fn init_telemetry(config: &TelemetryConfig) {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(&config.log_level));

    let registry = tracing_subscriber::registry().with(filter);

    if config.log_format == "json" {
        let fmt_layer = fmt::layer().json().with_target(true).with_thread_ids(false);

        if let Some(tracer) = create_tracer(config) {
            let otel_layer = tracing_opentelemetry::layer().with_tracer(tracer);
            let _ = registry.with(fmt_layer).with(otel_layer).try_init();
        } else {
            let _ = registry.with(fmt_layer).try_init();
        }
    } else {
        let fmt_layer = fmt::layer().with_target(true);

        if let Some(tracer) = create_tracer(config) {
            let otel_layer = tracing_opentelemetry::layer().with_tracer(tracer);
            let _ = registry.with(fmt_layer).with(otel_layer).try_init();
        } else {
            let _ = registry.with(fmt_layer).try_init();
        }
    }
}

fn create_tracer(config: &TelemetryConfig) -> Option<Tracer> {
    if config.otel_endpoint.is_some() {
        let resource = Resource::builder_empty()
            .with_attributes([
                KeyValue::new("service.name", config.service_name.clone()),
                KeyValue::new("service.version", env!("CARGO_PKG_VERSION")),
            ])
            .build();

        let provider = SdkTracerProvider::builder()
            .with_resource(resource)
            .with_sampler(Sampler::AlwaysOn)
            .build();
        let tracer = provider.tracer(config.service_name.clone());

        global::set_text_map_propagator(
            opentelemetry_sdk::propagation::TraceContextPropagator::new(),
        );
        global::set_tracer_provider(provider.clone());
        let _ = TRACER_PROVIDER.set(provider);

        Some(tracer)
    } else {
        None
    }
}

/// Inject current OpenTelemetry trace context into a HashMap metadata container for propagation.
pub fn inject_trace_context(headers: &mut std::collections::HashMap<String, String>) {
    use opentelemetry::propagation::TextMapPropagator;
    let cx = opentelemetry::Context::current();
    let propagator = opentelemetry_sdk::propagation::TraceContextPropagator::new();
    propagator.inject_context(&cx, headers);
}

/// Extract OpenTelemetry trace context from a HashMap metadata container.
pub fn extract_trace_context(
    headers: &std::collections::HashMap<String, String>,
) -> opentelemetry::Context {
    use opentelemetry::propagation::TextMapPropagator;
    let propagator = opentelemetry_sdk::propagation::TraceContextPropagator::new();
    propagator.extract(headers)
}

/// Shut down telemetry provider and flush traces on exit.
pub fn shutdown_telemetry() {
    if let Some(provider) = TRACER_PROVIDER.get() {
        if let Err(error) = provider.shutdown() {
            tracing::warn!(%error, "failed to shut down the OpenTelemetry tracer provider");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn test_telemetry_config_defaults() {
        let config = TelemetryConfig::default();
        assert_eq!(config.service_name, "havenpay-service");
        assert_eq!(config.log_level, "info");
        assert_eq!(config.log_format, "json");
    }

    #[test]
    fn test_create_tracer_without_endpoint() {
        let config = TelemetryConfig {
            service_name: "test-service".to_string(),
            log_level: "debug".to_string(),
            log_format: "pretty".to_string(),
            otel_endpoint: None,
        };
        let tracer = create_tracer(&config);
        assert!(tracer.is_none());
    }

    #[test]
    fn test_trace_context_inject_and_extract() {
        let mut headers = HashMap::new();
        inject_trace_context(&mut headers);
        let _cx = extract_trace_context(&headers);
        // Does not panic and handles headers cleanly
    }

    #[test]
    fn test_w3c_traceparent_format_extraction() {
        use opentelemetry::trace::TraceContextExt;
        let mut headers = HashMap::new();
        headers.insert(
            "traceparent".to_string(),
            "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01".to_string(),
        );
        let cx = extract_trace_context(&headers);
        let span = cx.span();
        let span_ctx = span.span_context();
        assert!(span_ctx.is_valid());
        assert_eq!(
            span_ctx.trace_id().to_string(),
            "4bf92f3577b34da6a3ce929d0e0e4736"
        );
        assert_eq!(span_ctx.span_id().to_string(), "00f067aa0ba902b7");
    }

    #[test]
    fn test_shutdown_telemetry_no_panic() {
        shutdown_telemetry();
    }
}
