# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- Monorepo scaffold with Rust workspace (`api`, `common` crates)
- Axum-based API server with graceful shutdown
- Layered configuration (defaults, env vars, `.env` file)
- Structured JSON logging with `tracing`
- Request ID middleware (X-Request-Id propagation)
- Request/response logging middleware
- Health check endpoints: `/`, `/health`, `/ready`, `/live`, `/version`
- Typed API error responses with standardised format
- Initial database migration (users, devices, sessions, audit_logs stubs)
- Docker Compose development stack (PostgreSQL 15, Redis 7, Prometheus, Grafana)
- Multi-stage Dockerfile for production builds
- GitHub Actions CI pipeline (format, lint, build, test, audit)
- Project documentation (README, SETUP, ARCHITECTURE, SECURITY, CONTRIBUTING)
