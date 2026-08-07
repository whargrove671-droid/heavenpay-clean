# HavenPay Architecture Package

This package captures a ten-chunk architecture for a secure, privacy-preserving humanitarian remittance platform using the Lightning Network. It is a technical blueprint, not a production deployment or legal/compliance determination.

## Scope and guardrails

The design protects user data through encryption, minimised collection, strong authentication, non-custodial patterns where feasible, and auditable operations. It must **not** include transaction masking, sanctions evasion, concealment of beneficiaries, privacy-coin conversion for concealment, or functionality intended to obstruct law enforcement. Deployments must obtain jurisdiction-specific legal, regulatory, sanctions, AML/CFT, consumer-protection, licensing, and data-protection advice.

## Contents

- `havenpay/docs/ARCHITECTURE.md` — Canonical architecture documentation.
- `havenpay/docs/SETUP.md` — System setup and local development guide.
- `havenpay/docs/SECURITY.md` — Security governance policy.
- `PROJECT_ROADMAP.md` — Sequenced implementation plan.
- `ANTI_GRAVITY_PROMPT.txt` — Implementation brief for an AI coding agent.

## System at a glance

```text
React web / Flutter mobile
          | TLS
       Rust API
  /       |       \\
Auth   Payments   Ledger ---- Treasury
          |          |          |
     Lightning node PostgreSQL Audit trail
          |
   Notifications / monitoring / operations
```

Key properties: Rust/Axum services; PostgreSQL-backed, append-only double-entry accounting; Lightning invoices and settlement reconciliation; passkey-first identity; transparent 1% fee accounting; Docker/Kubernetes deployment; CI/CD; observability; and security governance.
