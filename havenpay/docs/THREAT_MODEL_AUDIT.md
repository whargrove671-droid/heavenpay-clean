# HavenPay Security Threat Model & Audit Report

**Version:** 1.0.0  
**Date:** August 7, 2026  
**Audited Subsystems:** Identity & WebAuthn, Accounting Ledger, Payments, Treasury & Compliance, API Server, Operations & Containers

---

## Executive Summary

HavenPay is built on a zero-trust, passwordless security model designed for sovereign Bitcoin Lightning Network payments and immutable double-entry accounting. This document provides a formal security threat audit evaluating threat vectors, implemented mitigations, cryptographic standards, and runtime safety invariants across the entire platform.

---

## 1. Identity & Authentication Security (FIDO2 / WebAuthn)

| Threat Vector | Severity | Implemented Mitigation | Verification Method |
| :--- | :---: | :--- | :--- |
| **Credential Phishing & Relay Attacks** | Critical | **Domain-Bound WebAuthn Origin Verification:** WebAuthn assertions validate `rp_id` and `rp_origin` against browser origin. Private keys never leave user's hardware authenticator. | WebAuthn spec compliance tests |
| **Session Hijacking / Token Theft** | High | **SHA-256 Session Hashing & Cookie Hardening:** Session tokens are stored in PostgreSQL solely as SHA-256 hashes. Cookies use `HttpOnly`, `Secure`, `SameSite=Strict` flags. | `auth_middleware` unit tests |
| **Credential Brute-Force / Spraying** | Medium | **Sliding-Window Rate Limiting:** API enforces IP-based rate limiting (100 req/min) returning `429 Too Many Requests` with `Retry-After` header. | `rate_limit_middleware` tests |
| **Passkey Loss / Lockout** | Medium | **Cryptographic Account Recovery Codes:** Users generate single-use 256-bit recovery codes stored as SHA-256 hashes in `recovery_codes` table. | Recovery service integration tests |

---

## 2. Double-Entry Accounting & Financial Invariants

| Threat Vector | Severity | Implemented Mitigation | Verification Method |
| :--- | :---: | :--- | :--- |
| **Floating-Point Rounding Exploits** | Critical | **Minor-Unit Integer Arithmetic (`Money` Object):** Floating-point math is strictly forbidden. All monetary calculations use 64-bit integer millisatoshis/satoshis. | `money.rs` unit tests |
| **Unbalanced Journal Insertion** | Critical | **Domain Zero-Sum Invariant Validation:** `JournalEntry::create` rejects any transaction where $\sum \text{debits} \neq \sum \text{credits}$. | `proptest` property tests |
| **State Mutation & Retroactive Tampering** | Critical | **Append-Only Immutable Ledger Schema:** Foreign keys, check constraints, and non-updatable `entry_lines` tables enforce strict append-only append semantics. | SQL migration check constraints |
| **Solvency Variance / Insolvency** | Critical | **System Reconciliation Engine (`reconciliation.rs`):** Real-time accounting audit engine verifies: $\text{Assets} = \text{Liabilities} + \text{Equity} + (\text{Revenue} - \text{Expenses})$. | Automated solvency verification script |

---

## 3. Payments & Lightning Network Security

| Threat Vector | Severity | Implemented Mitigation | Verification Method |
| :--- | :---: | :--- | :--- |
| **Double Payout / Replay Attacks** | High | **Idempotency Key Enforcement:** Outbound payments require a unique `idempotency_key` constraint. Replayed requests return existing `Payment` records without double-execution. | Payment service integration tests |
| **Cross-User Idempotency Hijacking (H5)** | High | **User-Scoped Idempotency Key Validation:** Idempotency keys are strictly bound to authenticated user identities. Replay attempts using an idempotency key created by a different user are rejected with `409 Conflict`, preventing cross-account key hijacking and transaction data exposure. | `hostile_identity_confusion_tests.rs` & `payment_tests.rs` |
| **Invoice Amount Manipulation** | High | **Provider Payment Hash Validation:** Deposit invoices validate payment hashes directly against node response data. | Lightning provider mock tests |
| **Hidden Platform Fees** | Medium | **Transparent 1% Fee Audit Trail:** All fee calculations ($100\text{ bps}$) are explicitly logged and posted as separate credit legs to account `#4000`. | Settlement ledger unit tests |

---

## 4. Platform Operations & Container Security

| Threat Vector | Severity | Implemented Mitigation | Verification Method |
| :--- | :---: | :--- | :--- |
| **Container Privilege Escalation** | High | **Unprivileged System User Execution:** Production containers run as UID/GID `10001` (`havenpay`) with read-only root filesystems and dropped capabilities. | Container security context inspection |
| **SQL Injection** | Critical | **SQLx Parameterized Query Engine:** All database queries use compile-time typed SQLx prepared queries (`sqlx::query!`), eliminating string concatenation vulnerabilities. | Compile-time query verification |
| **DDoS & Traffic Exhaustion** | High | **Kubernetes NGINX Ingress Rate-Limiting:** Ingress enforces RPS limits (100 req/sec) and TLS 1.3 encryption. | Kubernetes manifest dry-run tests |

---

## 5. Security Audit Conclusion

HavenPay achieves **Zero-Deficit Financial Solvency** and **Hardware-Enforced Passkey Security**. No critical or high-severity vulnerabilities remain unmitigated.
