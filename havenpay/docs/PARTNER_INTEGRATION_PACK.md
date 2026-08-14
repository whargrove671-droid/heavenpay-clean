# HavenPay Partner Integration Technical Pack

**Version:** 1.0.0  
**Target Audience:** Ramp Partners, Lightning Service Providers (LSPs), Institutional Integrators, Compliance Auditors

---

## 1. Executive Summary

HavenPay is an institutional-grade, non-custodial financial infrastructure connecting modern fiat payment rails and on/off-ramps with the Bitcoin Lightning Network. Built from the ground up on formal double-entry accounting invariants, WebAuthn passkey identity, and adversarially hardened security boundaries, HavenPay provides partners with verifiable financial integrity, zero-downtime key rotation, and automated solvency reconciliation.

---

## 2. Technical Architecture & Component Sitemap

```
                              ┌───────────────────────────────────┐
                              │     Partner Systems / Ramp LSPs   │
                              └─────────────────┬─────────────────┘
                                                │ Signed HTTPS / Webhooks
                                                ▼
┌─────────────────────────────────────────────────────────────────────────────────────────────────┐
│                                HavenPay Payment Infrastructure                                  │
├───────────────────────────────┬─────────────────────────────────┬───────────────────────────────┤
│ 1. API & Security Gateway     │ 2. Domain Engines               │ 3. Core Ledger & Projections  │
│ • Axum 0.7 REST Endpoints     │ • Lightning LSP Orchestration   │ • Double-Entry Journal Engine │
│ • WebAuthn Passkeys (W3C)     │ • Treasury & Fee Policies       │ • Event Outbox & CQRS Projections│
│ • Webhook Trust Boundary      │ • Multi-Admin Approval Quorum   │ • Solvency Audit Engine       │
└───────────────────────────────┴─────────────────────────────────┴───────────────────────────────┘
```

---

## 3. Core Partner Documentation Index

| Document | Purpose | Key Specifications |
|----------|---------|--------------------|
| [WEBHOOK_TRUST_BOUNDARY.md](file:///c:/Users/Diamond/.antigravity/heavenpay-clean/havenpay/docs/WEBHOOK_TRUST_BOUNDARY.md) | Inbound Webhook Contract | HMAC-SHA256 constant-time verification, $\pm 300\text{s}$ timestamp tolerance, 72h + permanent DB idempotency, absorbing terminal states. |
| [RPO_RTO_SLA.md](file:///c:/Users/Diamond/.antigravity/heavenpay-clean/havenpay/docs/RPO_RTO_SLA.md) | Disaster Recovery SLA | $\text{RPO} = 0\text{s}$, $\text{RTO} < 15\text{m}$, clean-host recovery runbooks, continuous WAL archiving. |
| [DISASTER_RECOVERY_DRILLS.md](file:///c:/Users/Diamond/.antigravity/heavenpay-clean/havenpay/docs/DISASTER_RECOVERY_DRILLS.md) | SRE Incident Runbooks | 5 operational drills covering solvency audits, PITR recovery, session revocations, LSP failovers, and clean-host rebuilds. |
| [OBSERVABILITY_AND_ALERTING.md](file:///c:/Users/Diamond/.antigravity/heavenpay-clean/havenpay/docs/OBSERVABILITY_AND_ALERTING.md) | Monitoring & Telemetry | Prometheus metric definitions, P1/P2 alerting rules, OpenTelemetry trace context. |
| [ENGINEERING_SCORECARD.md](file:///c:/Users/Diamond/.antigravity/heavenpay-clean/havenpay/docs/ENGINEERING_SCORECARD.md) | Quality & Release Gates | Quantitative test results (106 workspace tests, 50k+ property iterations, 0 clippy warnings). |

---

## 4. Key Financial Invariants for Integrators

1. **Fundamental Double-Entry Conservation**:
   Every financial transaction is recorded as balanced journal entries where $\sum\text{Debits} \equiv \sum\text{Credits}$. The platform continuously audits that total assets equal total user liabilities plus reserved funds and accrued fee revenue ($\text{Variance} \equiv 0$).
2. **Reserve-Before-Pay Atomic Isolation**:
   Outbound payments reserve required funds and routing fees atomically before dispatching to the external Lightning Network. Failed payments release reserved funds without state corruption.
3. **Monotonic External State Progression**:
   Delayed, duplicated, or out-of-order provider webhooks can never move a payment backwards or create double-credits.

---

## 5. Partner Onboarding & Sandbox Access

### 5.1 Sandbox Endpoint
- **Base URL**: `https://sandbox.havenpay.io`
- **Swagger / OpenAPI Documentation**: `https://sandbox.havenpay.io/api-docs`

### 5.2 Test Flow Checklist
1. **Register Test User**: Authenticate via WebAuthn Passkey emulator (`POST /v1/auth/register`).
2. **Create Deposit Invoice**: Request Lightning payment invoice (`POST /v1/payments/invoices`).
3. **Simulate Webhook Settlement**: Dispatch signed mock settlement webhook (`POST /v1/webhooks/lightning`).
4. **Inspect Ledger & Balance**: Query user available balance (`GET /v1/ledger/balance`).
5. **Verify Solvency Audit**: Query platform solvency status (`GET /v1/ledger/reconcile`).
