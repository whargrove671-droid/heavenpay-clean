# HavenPay

An open-source, secure, privacy-preserving Lightning and Chaumian Ecash remittance platform.

## Overview

HavenPay enables fast, ultra-low-cost cross-border remittances using the Bitcoin Lightning Network and a built-in Chaumian Ecash Mint (Cashu protocol). The platform prioritises user financial privacy through cryptographic blind signatures, WebAuthn passkey identity, transparent 1% fee accounting, and append-only double-entry ledger auditability.

## Architecture

```text
       React Web Client (frontend/web) / Flutter Mobile (future)
                                │ TLS
                         Rust API (Axum)
         ┌────────────┬─────────┼──────────┬───────────┐
         │            │         │          │           │
    Identity      Payments   Ledger    Treasury      Ecash
  (WebAuthn)     (Lightning) (Double   (1% Fees &   (Cashu Mint
                             Entry)    Approvals)     BDHKE)
         │            │         │          │           │
         └────────────┴────┬────┴──────────┴───────────┘
                           │
             PostgreSQL 15 (SQLx / Migrations)
       (Append-only ledger, outbox & ecash spent secrets)
                           │
    ┌──────────────────────┼──────────────────────┐
    │                      │                      │
Lightning Node    Platform Verification     Observability
(CLN / LND)      Suite (Replay Engine)   (Prometheus/Grafana)
```

## Quick Start

See [docs/SETUP.md](docs/SETUP.md) for detailed local development instructions.

```bash
# 1. Clone and configure environment
cp .env.example .env

# 2. Start infrastructure services (PostgreSQL, Redis, Prometheus, Grafana)
docker compose -f infrastructure/docker/docker-compose.yml up -d

# 3. Initialise database migrations & system seed accounts
./scripts/init-db.sh

# 4. Start the Rust API backend (with OpenAPI Swagger UI at http://localhost:8080/api-docs)
cd backend && cargo run -p havenpay-api

# 5. (Optional) Run the React Web Client
cd frontend/web && npm install && npm run dev
```

## Project Structure

```text
havenpay/
├── backend/                   # Rust workspace crates (Axum backend)
│   ├── api/                   # REST routing, Swagger UI, security middleware & idempotency
│   ├── common/                # Shared domain types, ApiError, OpenTelemetry tracing
│   ├── ecash/                 # Chaumian Ecash Mint (Cashu NUTs, BDHKE, double-spend store)
│   ├── identity/              # Passkey-first WebAuthn, sessions, RBAC & audit repository
│   ├── ledger/                # Append-only double-entry accounting engine & balance projection
│   ├── payments/              # Lightning payment lifecycle, settlement & outbox publisher
│   └── treasury/              # 1% fee policy engine, multi-admin approvals & compliance
├── frontend/
│   └── web/                   # React 18 + TypeScript client (Passkeys, Cashu/QR, Ledger UX)
├── infrastructure/            # Docker, Kubernetes manifests, Terraform & Prometheus/Grafana alerts
├── docs/                      # Architecture, Security, Ecash, Verification & ADR documentation
├── tests/                     # Test hierarchy (unit, integration, property, load, verification)
├── scripts/                   # Development, database initialization, and solvency verification scripts
└── .github/                   # CI/CD workflows and deployment pipelines
```

## Key Properties & Innovations

- **Rust/Axum** microservices built on hexagonal domain architecture.
- **Chaumian Ecash Mint (`havenpay-ecash`)**: Implements Cashu NUT-00 to NUT-07 with Blind Diffie-Hellman Key Exchange (BDHKE over secp256k1) for Tornado Cash-level transaction privacy on Layer 2.
- **PostgreSQL** append-only double-entry accounting ledger (`havenpay-ledger`) guaranteeing balanced journal entries.
- **Passkey-first Identity (`havenpay-identity`)**: FIDO2 / WebAuthn primary authentication without passwords, email, or phone requirements.
- **Transparent 1% Fee Accounting (`havenpay-treasury`)**: Direct ledger posting (Account 4000 Revenue) with multi-admin approval workflows.
- **Transactional Outbox & Dead-Letter Queue**: Poison message isolation (`DeadLetter`), exponential backoff retries, and CQRS projection sequence replaying.
- **Platform Verification Suite (`tests/verification`)**: Automated balance replay engine proving zero divergence across event streams.
- **OpenAPI 3.1 & Swagger UI**: Auto-generated interactive API documentation at `/api-docs`.
- **Hardened Security & Observability**: Security headers middleware, composite SHA-256 idempotency signatures, Docker/Kubernetes IaC, and Prometheus/Grafana dashboards with solvency alerts (`LedgerUnbalancedCritical`).

## Documentation Index

- [Architecture Overview](docs/ARCHITECTURE.md)
- [Local Setup Guide](docs/SETUP.md)
- [Zero-Capital Bootstrap & Liquidity Guide](docs/BOOTSTRAP_LIQUIDITY_GUIDE.md)
- [Security Policy & Governance](docs/SECURITY.md)
- [Chaumian Ecash Mint Specification](docs/ECASH.md)
- [Passkey & Identity Design](docs/IDENTITY.md)
- [Platform Verification Suite Guide](docs/VERIFICATION.md)
- [Engineering Scorecard & Quality Gates](docs/ENGINEERING_SCORECARD.md)
- [Security Threat Model Audit](docs/THREAT_MODEL_AUDIT.md)
- [Disaster Recovery Drills Runbook](docs/DISASTER_RECOVERY_DRILLS.md)
- [v1.0 Release Notes](docs/RELEASE_NOTES_v1.0.md)
- [Architecture Decision Records (ADRs 0001–0007)](docs/architecture/adr/)
- [Contributing Guidelines](CONTRIBUTING.md)
- [Changelog](CHANGELOG.md)

## Compliance Notice

> **This software is a technical implementation. Deployment requires jurisdiction-specific licensing, AML/CFT, sanctions screening, consumer-protection, and data-protection legal review. No compliance is claimed by the existence of this code.**

## Licence

[MIT](LICENCE) — see `LICENCE` for details.

