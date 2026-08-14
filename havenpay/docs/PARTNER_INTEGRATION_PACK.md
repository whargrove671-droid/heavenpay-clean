# HavenPay Partner Integration Technical Pack

**Version:** 1.1.0  
**Status:** Canonical Commercial Standard  
**Target Audience:** Ramp Partners, Lightning Service Providers (LSPs), Institutional Integrators, Due Diligence Auditors

---

## Executive Overview

This Technical Pack provides partner engineering, security, and compliance teams with a structured evaluation of HavenPay's payment infrastructure, integration contracts, failure resilience, and verification evidence.

```
                  ┌────────────────────────────────────────────────────────┐
                  │          Five Core Questions for Integrators           │
                  ├────────────────────────────────────────────────────────┤
                  │ 1. What does HavenPay do?                              │
                  │ 2. What does the partner do? (Responsibility Matrix)   │
                  │ 3. How do we integrate? (API & Webhook v1 Standard)    │
                  │ 4. What happens when things fail? (Resilience & DLQ)   │
                  │ 5. How do we know HavenPay is trustworthy? (Evidence)  │
                  └────────────────────────────────────────────────────────┘
```

---

## Question 1: What Does HavenPay Do?

HavenPay is an institutional-grade, non-custodial financial infrastructure connecting modern fiat payment rails and on/off-ramps with the Bitcoin Lightning Network. Built on formal double-entry accounting invariants, WebAuthn passkey identity, and adversarially verified state machines, HavenPay orchestrates:
- **Instant Lightning Payments**: Inbound invoice generation, settlement processing, and outbound payment routing.
- **Double-Entry Balance Authority**: An immutable accounting engine where every satoshi is conserved ($\sum\text{Debits} \equiv \sum\text{Credits}$) and platform variance is continuously proven to be zero ($\text{Variance} \equiv 0$).
- **Reserve-Before-Pay Pattern**: Outbound funds are atomically locked before dispatch and automatically released upon definitive provider failure.

---

## Question 2: What Does the Partner Do? (Responsibility Matrix)

| Operational Domain | Partner Responsibility | HavenPay Responsibility |
|--------------------|------------------------|-------------------------|
| **Webhook Delivery** | Dispatch signed HTTPS POST notifications with NTP timestamp and unique Event ID | Verify HMAC-SHA256 signature, check replay window, and deduct duplicate requests |
| **Secret Management** | Securely store shared secret; rotate keys via 72h dual-key window | Provide constant-time verification; support dual-key overlap and instant revocation |
| **Retry & Backoff** | Retry unacknowledged notifications using exponential backoff (max 8 attempts) | Maintain 72h fast deduplication cache + permanent DB uniqueness constraints |
| **Time Synchronization** | Maintain server clocks within $\pm 100\text{ms}$ of UTC using NTP (RFC 5905) | Enforce $\pm 300\text{s}$ temporal sanity check |
| **Incident Escalation** | Acknowledge P1 incident alerts via dedicated technical contact | Maintain DLQ storage and automated solvency reconciliation |

---

## Question 3: How Do We Integrate?

### 3.1 REST API & OpenAPI 3.1
- **Sandbox Base URL**: `https://sandbox.havenpay.io`
- **OpenAPI Schema**: `https://sandbox.havenpay.io/api-docs/openapi.json`
- **Swagger Interactive UI**: `https://sandbox.havenpay.io/swagger-ui`

### 3.2 Webhook Trust Boundary Specification v1.0
All inbound webhooks must adhere to [WEBHOOK_TRUST_BOUNDARY.md](file:///c:/Users/Diamond/.antigravity/heavenpay-clean/havenpay/docs/WEBHOOK_TRUST_BOUNDARY.md):
- **Headers**: `X-HavenPay-Signature`, `X-HavenPay-Timestamp`, `X-HavenPay-Event-Id`.
- **Signature**: $\text{HMAC-SHA256}(\text{Secret}, \text{Timestamp} \mathbin{\Vert} \text{"."} \mathbin{\Vert} \text{RawBody})$.
- **Verification**: Evaluated through a 5-layer defense-in-depth pipeline.

---

## Question 4: What Happens When Things Fail?

HavenPay's architecture is engineered around the principle that **failures are normal operating conditions**:

```
       ┌─────────────────────────────────────────────────────────────┐
       │                 Failure Mode Handling                       │
       ├─────────────────────────┬───────────────────────────────────┤
       │ Failure Scenario        │ HavenPay Engine Guarantee         │
       ├─────────────────────────┼───────────────────────────────────┤
       │ Duplicate Webhook       │ Idempotent 200 OK; ΔLedger == 0   │
       │ Delayed "Pending" Notice│ State never regresses (Monotonic) │
       │ Unmapped Payment Hash   │ Safe no-op; Zero ledger mutation  │
       │ Ambiguous Timeout       │ Funds retained in reservation     │
       │ Definitive Failure      │ Reservation rolled back to user   │
       │ Host Crash / Loss       │ Cold replay 1..N; Variance == 0   │
       │ Max Retries Exhausted   │ Routed to DLQ + P1 On-Call Alert  │
       └─────────────────────────┴───────────────────────────────────┘
```

---

## Question 5: How Do We Know HavenPay is Trustworthy?

HavenPay provides prospective partners with transparent, reproducible technical evidence:

1. **Deterministic Chaos Verification**:
   - 1,000+ randomized iterations combining legitimate traffic, malicious hostile attacks, provider timeouts, database partitions, and mid-flight SIGKILL crashes verified against an independent Canonical Reference Oracle.
2. **Clean-Host Disaster Recovery Rehearsal**:
   - Automated 9-step disaster recovery test ([clean_host_dr_rehearsal_tests.rs](file:///c:/Users/Diamond/.antigravity/heavenpay-clean/havenpay/backend/ledger/tests/clean_host_dr_rehearsal_tests.rs)) proving that following total primary host destruction, state is restored on fresh infrastructure with zero solvency variance and live payment processing resumes.
3. **Comprehensive Release Scorecard**:
   - Monitored via [ENGINEERING_SCORECARD.md](file:///c:/Users/Diamond/.antigravity/heavenpay-clean/havenpay/docs/ENGINEERING_SCORECARD.md) (109 passing automated tests, 0 compiler/clippy warnings, 50,000+ property test runs).
4. **Disaster Recovery SLA & Observability**:
   - Target $\text{RPO} = 0\text{s}$, Target $\text{RTO} < 15\text{m}$ ([RPO_RTO_SLA.md](file:///c:/Users/Diamond/.antigravity/heavenpay-clean/havenpay/docs/RPO_RTO_SLA.md)).
   - Real-time Prometheus metrics & P1 alerting ([OBSERVABILITY_AND_ALERTING.md](file:///c:/Users/Diamond/.antigravity/heavenpay-clean/havenpay/docs/OBSERVABILITY_AND_ALERTING.md)).
