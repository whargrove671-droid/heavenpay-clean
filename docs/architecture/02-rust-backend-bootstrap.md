# Chunk 2 — Rust Backend Bootstrap

Establish a Rust stable workspace with Axum, Tokio, SQLx/PostgreSQL, `config`/`dotenvy`, `tracing`, Serde, UUID, Chrono, `thiserror`, and `anyhow`. The API service is an edge layer for routing, validation, authentication middleware, rate limiting, orchestration, and consistent responses; keep domain rules in services.

Initial schema: users, devices, sessions, payments, ledger entries, audit logs, treasury accounts, and notifications, evolved through versioned migrations. Create a configurable SQLx pool with health checks, timeouts, reconnect behaviour, and graceful shutdown.

Expose `/`, `/health`, `/ready`, `/live`, and `/version`. Apply request ID, structured logging, compression, authentication, rate limiting, validation, handler, and response logging middleware. Construct shared application state once at startup and inject database, configuration, and domain services rather than using global mutable state.

Provide Docker development services for API, PostgreSQL, Redis, Prometheus, and Grafana. CI runs format, lint, build, unit tests, integration tests, dependency audit, and licence checks. Shutdown should stop acceptance, drain active requests, flush logs, close pools, and exit cleanly.
