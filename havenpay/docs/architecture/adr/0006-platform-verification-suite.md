# ADR 0006: Dedicated Platform Verification Suite & Test Hierarchy

## Status
Accepted

## Context
High-reliability fintech software requires proving that the *entire platform* remains internally consistent under operating conditions, node crashes, and disaster recovery scenarios. Unit and integration tests validate isolated components, but do not continuously prove overall system invariants like zero balance drift, cold-start projection recovery, or outbox dead-letter isolation.

## Decision
We establish a dedicated `tests/` directory hierarchy with an explicit `verification/` suite:
```text
tests/
├── unit/
├── integration/
├── property/
├── load/
├── chaos/
└── verification/
```
1. **Scope of Verification Suite**: Long-running end-to-end checks validating:
   - Full event log replay against live projections with zero balance divergence.
   - Point-in-time snapshot restoration and partial sequence catch-up rebuilding.
   - Mathematical double-entry equality (`SUM(debits) == SUM(credits)`) across multi-legged entries and reversals.
   - Outbox publisher exponential backoff and Dead-Letter Queue (DLQ) poison event isolation.
   - Disaster recovery cold-start reconciliation from event history.
2. **CI Quality Gate**: Execution of the verification suite is a mandatory gate before production deployment.

## Consequences
- **Positive**: Empirical proof of system-wide reliability, financial correctness, and fault tolerance; early detection of state divergence.
- **Negative**: Requires maintaining end-to-end verification harnesses and running long-running verification suites in CI pipelines.
