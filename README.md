# HavenPay Architecture Package

HavenPay is a secure, transparent humanitarian remittance platform leveraging Bitcoin's Lightning Network, append-only double-entry accounting, and WebAuthn passkey identity.

## Overview

This repository contains the architecture specification, production implementation, verification suites, and operational runbooks for HavenPay. The platform enables instant, low-cost cross-border remittances with transparent fee accounting (1% platform fee) and full auditability across all transactions.

## System at a Glance

```text
       React Web Client (frontend/web) / Flutter Mobile (future)
                                │ TLS
                         Rust API (Axum)
          ┌────────────┬─────────┼──────────┬───────────┐
          │            │         │          │           │
     Identity      Payments   Ledger    Treasury      Common
   (WebAuthn)     (Lightning) (Double   (1% Fees &   (Shared)
                              Entry)    Approvals)
          │            │         │          │           │
          └────────────┴────┬────┴──────────┴───────────┘
                            │
              PostgreSQL 15 (SQLx / Migrations)
              (Append-only ledger & outbox)
                            │
     ┌──────────────────────┼──────────────────────┐
     │                      │                      │
Lightning Node    Platform Verification     Observability
(CLN / LND)      Suite (Replay Engine)   (Prometheus/Grafana)
```

## Core Architecture & Components

The backend is built as a modular Rust workspace (`havenpay/backend`) structured around hexagonal domain boundaries:

- **`havenpay-api`**: Axum web application server, REST routes, OpenAPI 3.1 spec & Swagger UI (`/api-docs`), security header middleware, and composite SHA-256 idempotency validation.
- **`havenpay-identity`**: Passkey-first WebAuthn authentication, session management, RBAC (`RequireAdmin`), account recovery codes, and tamper-evident audit logging.
- **`havenpay-ledger`**: Immutable append-only double-entry accounting engine, system chart of accounts, 3-legged balance projections, transaction reversals, and reconciliation audit engine.
- **`havenpay-payments`**: Lightning Network invoice lifecycle management, settlement execution, durable event publisher, and automatic ledger posting.
- **`havenpay-treasury`**: Transparent 1% platform fee policy engine, multi-admin approval workflows, and financial compliance reporting.
- **`havenpay-common`**: Core domain primitives, strongly typed error hierarchy (`ApiError`), tracing helpers, and OpenTelemetry trace propagation.

## Frontends & Verification

- **React Web Client (`havenpay/frontend/web`)**: Modern React 18 + TypeScript web client supporting WebAuthn passkey registration/sign-in, SVG QR code deposit invoices, 1% fee payment modals, real-time balance display, and administrative treasury management.
- **Platform Verification Suite (`havenpay/tests/verification`)**: Automated test suites verifying financial invariants, zero balance divergence via full event stream replay, CQRS projection cold-start rebuilding, transactional outbox DLQ recovery, and disaster recovery reconciliation.

## Repository Layout & Documentation Index

```text
havenpay/
├── backend/                  # Rust workspace (api, common, identity, ledger, payments, treasury)
├── frontend/web/             # React 18 + TypeScript Web Client
├── infrastructure/           # Docker Compose, Dockerfile.prod, Kubernetes manifests, Prometheus/Grafana
├── tests/                    # Unit, integration, property, load, chaos, and verification test suites
├── docs/                     # Comprehensive architecture and operational guides
│   ├── ARCHITECTURE.md       # Canonical architecture overview & component model
│   ├── SETUP.md              # Environment setup & local developer guide
│   ├── BOOTSTRAP_LIQUIDITY_GUIDE.md # Zero-capital launch & liquidity guide
│   ├── SECURITY.md           # Security policy & governance framework
│   ├── IDENTITY.md           # WebAuthn passkeys, sessions, RBAC & audit trail
│   ├── VERIFICATION.md       # Platform verification suite execution guide
│   ├── ENGINEERING_SCORECARD.md # Release quality gates & performance targets
│   ├── THREAT_MODEL_AUDIT.md # Formal security threat model & mitigations
│   ├── DISASTER_RECOVERY_DRILLS.md # Operational runbooks & recovery drills
│   ├── RELEASE_NOTES_v1.0.md # v1.0 Production Release Notes
│   └── architecture/adr/     # Architecture Decision Records (ADRs 0001–0006)
├── PROJECT_ROADMAP.md        # Sequenced 8-phase implementation roadmap
└── ANTI_GRAVITY_PROMPT.txt   # Original implementation specification
```

### Architecture Decision Records (ADRs)

- [ADR 0001: Append-Only Double-Entry Ledger Architecture](havenpay/docs/architecture/adr/0001-ledger-architecture.md)
- [ADR 0002: Transactional Outbox Pattern & Dead-Letter Queue](havenpay/docs/architecture/adr/0002-transactional-outbox.md)
- [ADR 0003: Event Bus Abstraction & Transport Decoupling](havenpay/docs/architecture/adr/0003-event-bus-abstraction.md)
- [ADR 0004: HTTP Idempotency Middleware & Request Signatures](havenpay/docs/architecture/adr/0004-idempotency-middleware.md)
- [ADR 0005: Application Service Layer Architecture](havenpay/docs/architecture/adr/0005-application-service-layer.md)
- [ADR 0006: Dedicated Platform Verification Suite & Test Hierarchy](havenpay/docs/architecture/adr/0006-platform-verification-suite.md)

## Compliance Notice

> **This software is a technical reference implementation. Deployment requires jurisdiction-specific licensing, AML/CFT, sanctions screening, consumer-protection, and data-protection legal review. No legal or regulatory compliance is claimed solely by the existence or execution of this code.**

## Licence

[MIT](LICENSE) — see `LICENSE` for details.
