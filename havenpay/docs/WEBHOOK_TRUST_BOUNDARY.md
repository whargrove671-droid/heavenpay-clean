# HavenPay Webhook Trust Boundary Specification

**Specification Version:** v1.0.0  
**Status:** Canonical API Contract (Standard)  
**Target Audience:** Lightning Service Providers (LSPs), Ramp Partners, Core Integrators, Security Auditors  
**Change Control:** Semantic Versioning (SemVer 2.0); backward-incompatible changes increment major version with a minimum 6-month partner migration window.

---

## 1. Overview & Trust Architecture

HavenPay connects to external financial networks (Bitcoin Lightning Network LSPs, on/off-ramps, and fiat clearinghouses) via asynchronous webhook notifications. Because external providers operate across untrusted public networks and may experience network partitioning, delayed retries, or hostile manipulation, HavenPay enforces a **zero-trust cryptographic boundary** on all inbound events.

---

## 2. Multi-Layered Defense-in-Depth Verification Pipeline

HavenPay evaluates inbound events through a **5-stage independent defense-in-depth pipeline**. No single mechanism acts as a single point of failure; every layer independently rejects invalid traffic:

```
 Inbound Webhook Request
           │
           ▼
 ┌────────────────────────────────────────────────────────────────────────┐
 │ Layer 1: Cryptographic Authentication                                  │
 │ • HMAC-SHA256 signature verification over raw body + timestamp         │
 │ • Constant-time comparison prevents timing side-channel attacks        │
 └───────────────────────────────────┬────────────────────────────────────┘
                                     │ Valid Signature
                                     ▼
 ┌────────────────────────────────────────────────────────────────────────┐
 │ Layer 2: Temporal & Clock Sanity                                       │
 │ • Strict tolerance window: |t_server - t_event| <= 300s (5 minutes)    │
 │ • NTP synchronization standard (RFC 5905)                              │
 └───────────────────────────────────┬────────────────────────────────────┘
                                     │ Valid Timestamp
                                     ▼
 ┌────────────────────────────────────────────────────────────────────────┐
 │ Layer 3: Resource & Monetary Binding                                   │
 │ • Pre-registered payment_hash match (foreign hashes safely dropped)    │
 │ • Exact amount_msat equality (zero under/overpayment side-effects)     │
 └───────────────────────────────────┬────────────────────────────────────┘
                                     │ Valid Resource
                                     ▼
 ┌────────────────────────────────────────────────────────────────────────┐
 │ Layer 4: Two-Tier Idempotency Engine                                   │
 │ • Tier 1: 72h In-Memory / Redis fast cache (< 5ms response)            │
 │ • Tier 2: Permanent database-level unique locking (infinite horizon)   │
 └───────────────────────────────────┬────────────────────────────────────┘
                                     │ First Receipt
                                     ▼
 ┌────────────────────────────────────────────────────────────────────────┐
 │ Layer 5: State Machine Monotonicity                                    │
 │ • Terminal absorbing states (Settled / Failed are irreversible)        │
 │ • Out-of-order pending notices never regress settled states            │
 └───────────────────────────────────┬────────────────────────────────────┘
                                     │ State Transition Allowed
                                     ▼
 ┌────────────────────────────────────────────────────────────────────────┐
 │ Double-Entry Ledger Commit: Debit Asset Clearing | Credit User / Fee   │
 └────────────────────────────────────────────────────────────────────────┘
```

---

## 3. Mandatory HTTP Headers

Every partner webhook request dispatched to HavenPay must include the following headers:

| Header Name | Type | Description | Example |
|-------------|------|-------------|---------|
| `X-HavenPay-Signature` | `String` | Cryptographic HMAC signature with version prefix | `t=1770998400,v1=9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08` |
| `X-HavenPay-Timestamp` | `Integer` | Unix epoch timestamp (seconds) of dispatch | `1770998400` |
| `X-HavenPay-Event-Id` | `UUID` | Unique event identifier for idempotency deduplication | `550e8400-e29b-41d4-a716-446655440000` |
| `Content-Type` | `String` | MIME type (must be application/json) | `application/json` |

---

## 4. Cryptographic Signature Verification & Key Rotation

### 4.1 Signature Scheme
Signatures are calculated using **HMAC-SHA256** over the concatenated timestamp and raw request body:

$$\text{SignedPayload} = \text{Timestamp} \mathbin{\Vert} \text{"."} \mathbin{\Vert} \text{RawBody}$$
$$\text{ExpectedSignature} = \text{HMAC-SHA256}(\text{SecretKey}, \text{SignedPayload})$$

### 4.2 Constant-Time Equality
To eliminate side-channel timing attacks, HavenPay compares the provided signature against the expected signature in **constant time**:

```rust
// Constant-time signature verification pattern
use subtle::ConstantTimeEq;

pub fn verify_signature(secret: &[u8], payload: &[u8], timestamp: u64, signature_hex: &str) -> bool {
    let mut mac = HmacSha256::new_from_slice(secret).expect("valid key length");
    mac.update(timestamp.to_string().as_bytes());
    mac.update(b".");
    mac.update(payload);
    
    let expected = mac.finalize().into_bytes();
    let provided = match hex::decode(signature_hex) {
        Ok(b) => b,
        Err(_) => return false,
    };
    
    expected.ct_eq(&provided).into()
}
```

### 4.3 Zero-Downtime Secret Rotation Runbook (v1 Standard)

1. **Step 1 — Initiation & Key Provisioning**:
   HavenPay provisions a new secret key (`K2`) and registers it under `HAVENPAY__WEBHOOK__SECONDARY_SECRET`.
2. **Step 2 — Dual-Acceptance Window (48–72 Hours)**:
   HavenPay verifies incoming signatures against `K1` (Primary). If `K1` fails, it falls back to `K2` (Secondary). A match on either key authorizes the request.
3. **Step 3 — Partner Cutover & Test Ping**:
   Partner switches outbound dispatch to sign with `K2` and invokes test validation endpoint (`POST /v1/webhooks/ping`).
4. **Step 4 — Promotion & Decommissioning**:
   HavenPay promotes `K2` to Primary and unsets Secondary. Old key `K1` is permanently revoked.
5. **Emergency Revocation Procedure**:
   If key compromise occurs, SRE immediately nullifies `K1` via administrative API, enforcing `K2` exclusively in $< 100\text{ms}$.

---

## 5. Clock Policy & Replay Boundary Defense

### 5.1 NTP Synchronization Standard
Partner systems **must** synchronize system clocks using the Network Time Protocol (NTP, RFC 5905) against Stratum 1/2 public servers (e.g. `time.cloudflare.com`, `pool.ntp.org`) with maximum allowable drift $\le \pm 100\text{ms}$.

### 5.2 Rejection Flow & Zero-Mutation Guarantee
1. If $t_{\text{event}} < t_{\text{server}} - 300$: Request is rejected with `401 Unauthorized` (`ERROR_CODE: WEBHOOK_TIMESTAMP_EXPIRED`).
2. If $t_{\text{event}} > t_{\text{server}} + 300$: Request is rejected with `401 Unauthorized` (`ERROR_CODE: WEBHOOK_TIMESTAMP_FUTURE`).
3. **Defense-in-Depth Note**: While timestamp validation provides temporal sanity checking, the primary defense against replay attacks remains the permanent database unique constraints in Layer 4.
4. **Guaranteed Invariant**: Any event rejected by the clock policy produces strictly zero ledger mutation ($\Delta\text{Ledger} = 0$, $\Delta\text{Reservations} = 0$).

---

## 6. Monotonic State Machine Invariants

```
      Created ────► Pending ────► Settled (Terminal Absorbing)
                         │
                         └──────► Failed  (Terminal Absorbing)
```

| Current Invoice State | Inbound Webhook Event | Engine Action | Resulting State | Financial Ledger Impact |
|-----------------------|-----------------------|---------------|-----------------|-------------------------|
| `Pending` | `PaymentSettled` | Post Ledger Entries $\rightarrow$ Mark Settled | `Settled` | $\Delta\text{Ledger} = \text{Amount}$ (User Liability + Fee) |
| `Settled` | `PaymentSettled` (Duplicate) | Acknowledge `200 OK` (Idempotent no-op) | `Settled` | $\Delta\text{Ledger} = 0$ (No double-credit) |
| `Settled` | `PaymentPending` (Delayed) | Ignore obsolete event $\rightarrow$ `200 OK` | `Settled` | $\Delta\text{Ledger} = 0$ (State never regresses) |
| `Failed` | `PaymentSettled` (Late Arrival) | Reject $\rightarrow$ Route to Compliance DLQ | `Failed` | $\Delta\text{Ledger} = 0$ (Terminal state lock) |
| *(Unmapped)* | `PaymentSettled` (Foreign Hash) | Reject $\rightarrow$ Safe `200 OK` / Audit Log | *(None)* | $\Delta\text{Ledger} = 0$ (Zero balance mutation) |

---

## 7. Two-Tier Idempotency Architecture & Dead-Letter Queue (DLQ)

### 7.1 Tier 1: High-Performance 72-Hour Deduplication Cache
- Retains processed `X-HavenPay-Event-Id` records in Redis/memory for **72 hours** for sub-5ms response times.

### 7.2 Tier 2: Permanent Database-Level Financial Idempotency
- **Guaranteed Invariant**: The 72-hour cache accelerates rejection. The database guarantees correctness. Even if a duplicate webhook arrives **years later**, database unique constraints (`UNIQUE(payment_hash)`, `UNIQUE(idempotency_key)`) guarantee strictly $\Delta\text{Ledger} \equiv 0$.

### 7.3 Dead-Letter Queue (DLQ) & Partner Retries
1. **Partner Retry Policy**: Exponential backoff (initial interval $2\text{s}$, multiplier $2.0$, max interval $300\text{s}$, max $8$ attempts).
2. **Dead-Letter Queue (DLQ)**: If processing fails due to internal unrecoverable errors after all retries, the payload is persisted to `webhook_dead_letter_queue` and triggers a **P1 SRE Alert**.

---

## 8. Versioning & Change Control Policy

- **Current Version**: `v1.0.0`
- **Deprecation Policy**: Minimum 6 months formal notice before deprecating contract versions.
- **Breaking Changes**: Any change to required headers, signature algorithm, or state transitions will be published as `v2.0.0` under a dedicated endpoint path (`/v2/webhooks/*`).
