# HavenPay

An open-source, secure, privacy-preserving Lightning-based remittance platform.

## Overview

HavenPay enables fast, low-cost cross-border remittances using the Bitcoin Lightning Network. The platform prioritises user privacy through data minimisation and encryption, transparent fee accounting, and auditable operations — while maintaining full regulatory compliance.

## Architecture

```text
React web / Flutter mobile
          | TLS
       Rust API (Axum)
  /       |       \
Auth   Payments   Ledger ── Treasury
          |          |         |
   Lightning node  PostgreSQL  Audit trail
          |
   Notifications / monitoring / operations
```

## Quick Start

See [docs/SETUP.md](docs/SETUP.md) for detailed local development instructions.

```bash
# 1. Clone and configure
cp .env.example .env

# 2. Start infrastructure
docker compose -f infrastructure/docker/docker-compose.yml up -d

# 3. Run migrations
./scripts/init-db.sh

# 4. Start the API
cd backend && cargo run -p havenpay-api
```

## Project Structure

```text
havenpay/
├── backend/           # Rust workspace (api, common, auth, ledger, etc.)
├── frontend/          # React + TypeScript web client (future)
├── mobile/            # Flutter/Dart iOS & Android (future)
├── shared/            # Protobuf contracts, SDKs, crypto (future)
├── infrastructure/    # Docker, Kubernetes, Terraform, monitoring
├── docs/              # Architecture, setup, security documentation
├── tests/             # Integration, end-to-end, load tests (future)
├── scripts/           # Development and operational scripts
└── .github/           # CI/CD workflows
```

## Key Properties

- **Rust/Axum** backend with hexagonal architecture
- **PostgreSQL** append-only double-entry ledger
- **Lightning Network** invoice and settlement processing
- **Passkey-first** WebAuthn identity
- **Transparent 1%** fee with auditable treasury
- **Docker/Kubernetes** deployment with observability

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Local Setup](docs/SETUP.md)
- [Security Policy](docs/SECURITY.md)
- [Contributing](CONTRIBUTING.md)
- [Changelog](CHANGELOG.md)

## Compliance Notice

> **This software is a technical implementation. Deployment requires jurisdiction-specific licensing, AML/CFT, sanctions screening, consumer-protection, and data-protection legal review. No compliance is claimed by the existence of this code.**

## Licence

[MIT](LICENCE) — see `LICENCE` for details.
