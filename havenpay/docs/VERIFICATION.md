# HavenPay Verification & Test Suite Guide

This document outlines the testing architecture, verification suite, and operational procedures for continuously proving platform consistency and failure resilience across HavenPay.

## 🏗️ Test Hierarchy Directory Structure

```text
tests/
├── unit/           # Fast unit tests for isolated functions & pure domain logic
├── integration/    # Subsystem integration tests (SQLx, API routes, DB migrations)
├── property/       # Proptest property-based invariant suites (randomized inputs)
├── load/           # Throughput, latency, and load benchmarking harness
├── chaos/          # Fault injection & outbox failure resilience tests
└── verification/   # End-to-end platform consistency & disaster recovery proving:
                    ├── event_replay_verification.rs
                    ├── projection_rebuild_verification.rs
                    ├── ledger_consistency_verification.rs
                    ├── outbox_recovery_verification.rs
                    └── reconciliation_disaster_recovery_verification.rs
```

---

## 🎯 Verification Suite Objectives

The `tests/verification` suite validates system-wide invariants rather than single components:

| Verification Target | Suite Module | Proof Target |
|---------------------|--------------|--------------|
| **Full Event Replay** | `event_replay_verification.rs` | Proves zero state divergence between replayed event streams and live projections. |
| **Projection Rebuild** | `projection_rebuild_verification.rs` | Validates cold-start projection rebuilding and point-in-time snapshot restoration. |
| **Ledger Consistency** | `ledger_consistency_verification.rs` | Enforces double-entry balance equality `SUM(debits) == SUM(credits)` across multi-legged entries and reversal transactions. |
| **Outbox Recovery** | `outbox_recovery_verification.rs` | Verifies at-least-once event delivery, retry backoff, and Dead-Letter Queue (DLQ) isolation. |
| **Disaster Recovery** | `reconciliation_disaster_recovery_verification.rs` | Proves system-wide financial reconciliation after complete node state loss. |

---

## 🚀 Running Tests

### Running Workspace Unit & Subsystem Tests
```bash
cargo test --workspace
```

### Running Property-Based Tests
```bash
cargo test -p havenpay-ledger --test ledger_property_tests
```

### Running the Platform Verification Suite
```bash
cargo test --test verification
```
