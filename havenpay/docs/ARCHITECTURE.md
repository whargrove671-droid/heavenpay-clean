# Architecture Overview

## System Diagram

```text
┌─────────────────────────────────────────────────────┐
│                    Clients                          │
│   React Web App          Flutter iOS/Android        │
└──────────┬──────────────────────┬───────────────────┘
           │ TLS                  │ TLS
           ▼                      ▼
┌─────────────────────────────────────────────────────┐
│                  Rust API (Axum)                    │
│  ┌──────────┐ ┌──────────┐ ┌──────────┐            │
│  │  Auth    │ │ Payments │ │  Ledger  │───Treasury  │
│  │ Service  │ │ Service  │ │ Service  │   Service   │
│  └────┬─────┘ └────┬─────┘ └────┬─────┘            │
│       │             │            │                  │
│  ┌────▼─────────────▼────────────▼─────┐            │
│  │         PostgreSQL (SQLx)           │            │
│  │  Append-only double-entry ledger    │            │
│  └─────────────────────────────────────┘            │
└─────────────┬───────────────────────────────────────┘
              │
              ▼
┌─────────────────────────┐  ┌────────────────────────┐
│  Lightning Node         │  │  Observability         │
│  (CLN or LND adapter)   │  │  Prometheus / Grafana  │
└─────────────────────────┘  │  Structured logging    │
                             └────────────────────────┘
```

## Design Principles

1. **Hexagonal / Domain-Oriented**: Business rules live in domain services, not in HTTP handlers or database layers. Adapters (HTTP, DB, Lightning) are replaceable.

2. **Append-Only Ledger**: Financial data is never edited or deleted. Corrections are reversing entries. Balances are derived from entries.

3. **Dependency Injection**: All services receive their dependencies (DB pool, config, external adapters) via constructor injection through `AppState`.

4. **Privacy Through Minimisation**: Collect only what's needed. Encrypt at rest and in transit. No secrets in logs. Output-safe errors.

5. **Transparent Accounting**: Every fee, movement, and settlement is recorded in balanced ledger entries tied to auditable accounts.

## Component Boundaries

| Component | Responsibility | Data Ownership |
|-----------|---------------|----------------|
| **API** | Routing, validation, middleware, orchestration | Request/response lifecycle |
| **Auth** | Identity, sessions, devices, RBAC | Users, devices, sessions |
| **Ledger** | Double-entry accounting, reconciliation | Journal entries, accounts |
| **Payments** | Lightning invoices, settlement lifecycle | Payment records |
| **Treasury** | Fee calculation, treasury accounting | Fee entries, treasury accounts |
| **Common** | Shared types, error codes | None (library) |

## Security Model

- Passkey-first WebAuthn identity
- Server-side sessions with expiration and revocation
- RBAC with least-privilege roles
- Rate limiting on authentication endpoints
- Append-only audit logging
- No secrets or PII in logs

## Compliance Notice

> Deployment requires jurisdiction-specific licensing, AML/CFT, sanctions screening, consumer-protection, and data-protection legal review. This architecture provides technical controls but does not constitute compliance.
