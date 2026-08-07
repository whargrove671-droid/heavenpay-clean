# HavenPay Architecture Package

This package captures a ten-chunk architecture for a secure, privacy-preserving humanitarian remittance platform using the Lightning Network. It is a technical blueprint, not a production deployment or legal/compliance determination.

## Scope and guardrails

The design protects user data through encryption, minimised collection, strong authentication, non-custodial patterns where feasible, and auditable operations. It must **not** include transaction masking, sanctions evasion, concealment of beneficiaries, privacy-coin conversion for concealment, or functionality intended to obstruct law enforcement. Deployments must obtain jurisdiction-specific legal, regulatory, sanctions, AML/CFT, consumer-protection, licensing, and data-protection advice.

## Contents

- `docs/architecture/01-monorepo-and-engineering-standards.md`
- `docs/architecture/02-rust-backend-bootstrap.md`
- `docs/architecture/03-identity-and-authentication.md`
- `docs/architecture/04-ledger-and-accounting.md`
- `docs/architecture/05-lightning-payment-processing.md`
- `docs/architecture/06-treasury-and-fee-management.md`
- `docs/architecture/07-web-application.md`
- `docs/architecture/08-mobile-applications.md`
- `docs/architecture/09-infrastructure-and-operations.md`
- `docs/architecture/10-security-governance-readiness.md`
- `PROJECT_ROADMAP.md` — sequenced implementation plan.
- `ANTI_GRAVITY_PROMPT.txt` — implementation brief for an AI coding agent.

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
