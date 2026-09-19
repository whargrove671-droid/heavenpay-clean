# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.3.0] - 2026-09-19

### Added
- **Production Lightning Node Adapters (`havenpay-payments`)**:
  - Implemented `LndRestProvider` for LND nodes communicating over REST (`/v1/invoices`, `/v1/channels/transactions`, `/v1/getinfo`) with Macaroon authentication (`Grpc-Metadata-macaroon`) and base64-to-hex cryptographic decoding.
  - Implemented `ClnRestProvider` for Core Lightning nodes over REST (`/v1/invoice`, `/v1/pay`, `/v1/getinfo`) with Rune token / Bearer header support.
  - Added dynamic provider factory `create_lightning_provider` supporting `mock`, `lnd`, and `cln` with graceful fallback.
  - Comprehensive adapter unit and integration test suite (`provider_adapter_tests.rs`).
- **Network & Infrastructure Telemetry Dashboard (`havenpay-web`)**:
  - Real-time `NetworkDashboard` with live 5-second polling, Lightning node health, channel capacity, and round-trip ping latency.
  - PostgreSQL connection pool active/idle status and query ping latency monitoring.
  - Gateway traffic and request throughput gauges (total requests, 2xx success rate, p50/p95 latency).
  - Live Prometheus `/metrics` exposition inspector with text filtering and one-click copy.
  - Cryptographic & financial architecture rail topology visualization.
  - Integrated `Network & Telemetry` tab into client `Navbar` and `App`.
- **API & Configuration Enhancements (`havenpay-api`)**:
  - Expanded `LightningConfig` with `macaroon` and `tls_cert_path` configuration.
  - Dynamically initialized `LightningProvider` based on environment/config in `main.rs`.
  - Updated critical path test coverage report (`docs/COVERAGE_REPORT.md`).

## [1.2.0] - 2026-08-09

### Removed
- **Transaction Mixing & Ecash Subsystem (`havenpay-ecash`)**:
  - Removed Chaumian Ecash Mint backend crate (`havenpay-ecash`) including Cashu protocol implementations (NUT-00 to NUT-07).
  - Removed blind signature cryptographic primitives (BDHKE over secp256k1).
  - Removed all 12 ecash REST API routes (`/v1/keys`, `/v1/mint`, `/v1/melt`, `/v1/swap`, `/v1/checkstate`, `/v1/info`).
  - Created reverse database migration `20260809000001_drop_ecash_schema.sql` to drop ecash tables and account `2010`.
  - Updated documentation to reflect a 100% transparent Lightning remittance architecture with full end-to-end accounting auditability.

## [1.1.0] - 2026-08-07

### Added
- **Production Architectural Hardening**:
  - Transactional Outbox Dead-Letter Queue (`DeadLetter` status) for isolating poison events when retries are exhausted.
  - Outbox Publisher exponential backoff strategy (`compute_exponential_backoff`), retry tracking, and failure metric logging.
  - Composite SHA-256 Idempotency Key request signatures (`HTTP Method + Path + Body Hash + User ID`) preventing cross-endpoint key collisions.
  - Strongly typed `EventEnvelope` and `EventMetadata` supporting schema versioning (`schema_version`), correlation IDs (`correlation_id`), causation tracking (`causation_id`), and producer tags.
  - CQRS projection sequence range replaying (`replay_from_sequence`) and zero-downtime snapshotting (`take_snapshot` / `restore_snapshot`).
  - OpenTelemetry W3C trace context header injection & extraction helpers (`inject_trace_context`, `extract_trace_context`).
  - Production `.unwrap()` remediation in `ApiError::into_response` (`unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)`).
  - HTTP Security Headers Middleware (`security_headers.rs`) enforcing `Content-Security-Policy`, `Strict-Transport-Security` (HSTS), `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy`, and `Permissions-Policy`.

- **Platform Verification Suite (`tests/verification`)**:
  - Dedicated testing directory hierarchy: `tests/unit`, `tests/integration`, `tests/property`, `tests/load`, `tests/chaos`, `tests/verification`.
  - Full Event Replay verification suite (`event_replay_verification.rs`) proving zero balance divergence across high-volume event streams.
  - Projection Rebuild & Snapshot Recovery suite (`projection_rebuild_verification.rs`) testing cold-start projection recovery.
  - Ledger Invariant Verification suite (`ledger_consistency_verification.rs`) proving double-entry equality across 3-legged entries and reversal transactions.
  - Outbox DLQ Recovery suite (`outbox_recovery_verification.rs`) testing subscriber fault tolerance and poison message routing.
  - Disaster Recovery Reconciliation suite (`reconciliation_disaster_recovery_verification.rs`) proving financial accounting recovery after total node state loss.
  - Complete operational testing guide (`docs/VERIFICATION.md`).
- **Architecture Decision Records (ADRs 0001 - 0006)**:
  - Formal ADR suite in `havenpay/docs/architecture/adr/`: Ledger Architecture (0001), Transactional Outbox (0002), Event Bus Abstraction (0003), Idempotency Middleware (0004), Application Service Layer (0005), and Platform Verification Suite (0006).
- **Engineering Scorecard Framework**:
  - Created [ENGINEERING_SCORECARD.md](file:///c:/Users/Diamond/.antigravity/havenpay-architecture-package/havenpay/docs/ENGINEERING_SCORECARD.md) establishing quantitative release quality gates ($p_{95}$ latency targets, zero-vulnerability policies, test coverage thresholds) and staged pre-beta rollout criteria.


## [1.0.0] - 2026-08-07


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
- Identity domain & HTTP handlers for WebAuthn passkey registration, authentication, device management, and sessions
- Tamper-evident security audit log module (`AuditRepository`, `PgAuditRepository`) and security event tracking
- Sliding-window in-memory and configurable rate limiting middleware (`rate_limit_middleware`) with `429 Too Many Requests`
- RBAC middleware (`RequireAdmin` extractor) for role-based route authorization
- Account recovery flow module (`generate_recovery_codes`, `PgRecoveryRepository`) and DB migration `20260807000003_recovery_codes.sql`
- OpenAPI 3.1 specification auto-generation and Swagger UI route (`/api-docs`) via `utoipa`
- `havenpay-ledger` crate (Phase 3 Accounting Engine): complete append-only double-entry ledger with `AccountRepository`, `PgAccountRepository`, `EntryRepository`, `PgEntryRepository`, `LedgerService`, `run_reconciliation` audit engine, property tests (`proptest`), REST API routes (`/v1/ledger/accounts`, `/v1/ledger/entries`, `/v1/ledger/accounts/:id/balance`, `/v1/ledger/reconcile`), and DB migration `20260807000004_ledger_schema.sql` with default system account seed data.
- `havenpay-payments` crate (Phase 4 Lightning Integration): `LightningProvider` trait, `MockLightningProvider`, deposit invoice lifecycle (`InvoiceRepository`, `PgInvoiceRepository`), outbound payment execution (`PaymentRepository`, `PgPaymentRepository`), automatic settlement double-entry posting to `havenpay-ledger` with 1% fee calculation, REST API endpoints (`/v1/payments/invoices`, `/v1/payments/invoices/:hash`, `/v1/payments/pay`, `/v1/payments/history`), unit/integration tests, and DB migration `20260807000005_payments_schema.sql`.
- `havenpay-treasury` crate (Phase 5 Treasury & Compliance): fee policy engine (`PolicyRepository`, `PgPolicyRepository`), multi-admin approval workflow (`ApprovalRepository`, `PgApprovalRepository`), financial compliance report exporter (`FinancialComplianceReport`), REST API endpoints (`/v1/treasury/policies`, `/v1/treasury/approvals`, `/v1/treasury/approvals/:id/approve`, `/v1/treasury/reports/financial`), unit/integration tests, and DB migration `20260807000006_treasury_schema.sql`.
- `havenpay-web` React/TypeScript Client Application (Phase 6): WebAuthn passkey registration/authentication (`passkey.ts`), real-time projected balance display (`BalanceCard.tsx`), Lightning deposit invoice generator & SVG QR code viewer (`DepositModal.tsx`), outbound payment modal with 1% fee calculation (`SendModal.tsx`), double-entry journal viewer (`LedgerHistory.tsx`), and admin treasury & compliance dashboard (`TreasuryAdmin.tsx`).
- Platform Operations & Infrastructure (Phase 7): hardened multi-stage production Dockerfile (`Dockerfile.prod`), Kubernetes deployment manifests (`deployment.yaml`, `service.yaml`, `ingress.yaml`, `configmap.yaml`), Prometheus metrics scraping (`prometheus.yml`), Alertmanager rules (`alerts.yml` with critical `LedgerUnbalancedCritical` solvency alerting), Grafana dashboard specs (`havenpay_dashboard.json`), and staged CI/CD GitHub Actions workflow (`deploy.yml`).
- Production Readiness & Final System Audit (Phase 8): formal security threat model (`THREAT_MODEL_AUDIT.md`), disaster recovery runbooks (`DISASTER_RECOVERY_DRILLS.md`), automated solvency verification script (`verify-solvency-and-health.sh`), and official v1.0 release notes (`RELEASE_NOTES_v1.0.md`).
- Docker Compose development stack (PostgreSQL 15, Redis 7, Prometheus, Grafana)
- Multi-stage Dockerfile for production builds
- GitHub Actions CI pipeline (format, lint, build, test, audit)
- Project documentation (README, SETUP, ARCHITECTURE, SECURITY, CONTRIBUTING)
