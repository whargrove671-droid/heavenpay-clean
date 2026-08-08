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
| **Identity** | User lifecycle, passkey registration/auth, sessions, RBAC | Users, devices, sessions, webauthn_credentials |
| **Ledger** | Double-entry accounting, reconciliation | Journal entries, accounts |
| **Payments** | Lightning invoices, settlement lifecycle | Payment records |
| **Treasury** | Fee calculation, treasury accounting | Fee entries, treasury accounts |
| **Ecash** | Chaumian ecash mint, blind signatures, double-spend prevention | Keysets, mint/melt quotes, spent secrets |
| **Common** | Shared types, error codes | None (library) |

## Security Model

- Passkey-first WebAuthn identity (implemented — see [IDENTITY.md](IDENTITY.md))
- Chaumian Ecash Mint for Tornado-Cash level transaction privacy (see [ECASH.md](ECASH.md))
- Pseudonymous accounts — no email or phone collected
- Server-side sessions with expiration and revocation
- Bearer tokens hashed at rest (SHA-256); raw token never stored
- WebAuthn sign-count validation to detect cloned authenticators
- RBAC with least-privilege roles
- Rate limiting on authentication endpoints *(planned)*
- Append-only audit logging
- No secrets or PII in logs

## Architecture Decision Records (ADRs)

For detailed architectural rationale and technical decisions, consult our ADR suite:
- [ADR 0001: Append-Only Double-Entry Ledger Architecture](file:///c:/Users/Diamond/.antigravity/havenpay-architecture-package/havenpay/docs/architecture/adr/0001-ledger-architecture.md)
- [ADR 0002: Transactional Outbox Pattern & Dead-Letter Queue](file:///c:/Users/Diamond/.antigravity/havenpay-architecture-package/havenpay/docs/architecture/adr/0002-transactional-outbox.md)
- [ADR 0003: Event Bus Abstraction & Transport Decoupling](file:///c:/Users/Diamond/.antigravity/havenpay-architecture-package/havenpay/docs/architecture/adr/0003-event-bus-abstraction.md)
- [ADR 0004: HTTP Idempotency Middleware & Request Signatures](file:///c:/Users/Diamond/.antigravity/havenpay-architecture-package/havenpay/docs/architecture/adr/0004-idempotency-middleware.md)
- [ADR 0005: Application Service Layer Architecture](file:///c:/Users/Diamond/.antigravity/havenpay-architecture-package/havenpay/docs/architecture/adr/0005-application-service-layer.md)
- [ADR 0006: Dedicated Platform Verification Suite & Test Hierarchy](file:///c:/Users/Diamond/.antigravity/havenpay-architecture-package/havenpay/docs/architecture/adr/0006-platform-verification-suite.md)
- [ADR 0007: Chaumian Ecash Mint Architecture for Layer 2 Privacy](file:///c:/Users/Diamond/.antigravity/havenpay-architecture-package/havenpay/docs/architecture/adr/0007-ecash-mint-architecture.md)

See [VERIFICATION.md](file:///c:/Users/Diamond/.antigravity/havenpay-architecture-package/havenpay/docs/VERIFICATION.md) for details on executing platform consistency verification suites, [BOOTSTRAP_LIQUIDITY_GUIDE.md](file:///c:/Users/Diamond/.antigravity/havenpay-architecture-package/havenpay/docs/BOOTSTRAP_LIQUIDITY_GUIDE.md) for zero-capital setup strategies, and [ENGINEERING_SCORECARD.md](file:///c:/Users/Diamond/.antigravity/havenpay-architecture-package/havenpay/docs/ENGINEERING_SCORECARD.md) for release quality gates and performance benchmark targets.



## Compliance Notice

> Deployment requires jurisdiction-specific licensing, AML/CFT, sanctions screening, consumer-protection, and data-protection legal review. This architecture provides technical controls but does not constitute compliance.

