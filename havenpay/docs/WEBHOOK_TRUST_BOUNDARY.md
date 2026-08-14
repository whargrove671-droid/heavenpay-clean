# HavenPay Webhook Trust Boundary & Partner Integration Contract

**Version:** 1.2.0  
**Status:** Canonical Release Standard  
**Target Audience:** Lightning Service Providers (LSPs), Ramp Partners, Core Integrators, Security Auditors

---

## 1. Overview & Trust Architecture

HavenPay connects to external financial networks (Bitcoin Lightning Network LSPs, on/off-ramps, and fiat clearinghouses) via asynchronous webhook notifications. Because external providers operate across untrusted public networks and may experience network partitioning, delayed retries, or hostile manipulation, HavenPay enforces a **zero-trust cryptographic boundary** on all inbound events.

```
       ┌───────────────────────────────┐
       │   External Partner / LSP      │
       │   (Lightning Node / Ramp)     │
       └───────────────┬───────────────┘
                       │ HTTPS POST (Signed Payload)
                       ▼
       ┌─────────────────────────────────────────────────────────────────┐
       │             HavenPay Webhook Trust Boundary Gate                │
       ├─────────────────────────────────────────────────────────────────┤
       │ 1. Timestamp & Replay Validation (|t_now - t_event| <= 300s)    │
       │ 2. Cryptographic HMAC-SHA256 Verification (Constant-Time)       │
       │ 3. Event Idempotency & Deduplication (X-HavenPay-Event-Id)      │
       │ 4. Resource & Invoice Binding (Registered Hash & MSAT Check)    │
       │ 5. Monotonic State Machine Evaluation (No State Regressions)    │
       └───────────────────────────────┬─────────────────────────────────┘
                                       │ Verified Event
                                       ▼
       ┌─────────────────────────────────────────────────────────────────┐
       │        HavenPay Atomic Journal & Double-Entry Ledger            │
       │   Debit Asset Clearing  |  Credit User Liability + Fee Revenue  │
       └─────────────────────────────────────────────────────────────────┘
```

---

## 2. Mandatory HTTP Headers

Every partner webhook request dispatched to HavenPay must include the following headers:

| Header Name | Type | Description | Example |
|-------------|------|-------------|---------|
| `X-HavenPay-Signature` | `String` | Cryptographic HMAC signature with version prefix | `t=1770998400,v1=9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08` |
| `X-HavenPay-Timestamp` | `Integer` | Unix epoch timestamp (seconds) of dispatch | `1770998400` |
| `X-HavenPay-Event-Id` | `UUID` | Unique event identifier for idempotency deduplication | `550e8400-e29b-41d4-a716-446655440000` |
| `Content-Type` | `String` | MIME type (must be application/json) | `application/json` |

---

## 3. Cryptographic Signature Verification

### 3.1 Signature Scheme
Signatures are calculated using **HMAC-SHA256** over the concatenated timestamp and raw request body:

$$\text{SignedPayload} = \text{Timestamp} \mathbin{\Vert} \text{"."} \mathbin{\Vert} \text{RawBody}$$
$$\text{ExpectedSignature} = \text{HMAC-SHA256}(\text{SecretKey}, \text{SignedPayload})$$

### 3.2 Constant-Time Equality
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

### 3.3 Zero-Downtime Key Rotation
HavenPay supports dual-key verification during partner key rotation windows:
1. `HAVENPAY__WEBHOOK__PRIMARY_SECRET`: Current active secret key.
2. `HAVENPAY__WEBHOOK__SECONDARY_SECRET`: Standby/pre-rotation secret key.
Requests matching either valid secret are accepted during transition.

---

## 4. Replay & Temporal Boundary Defense

1. **Clock Drift Tolerance**:
   $$|t_{\text{server}} - t_{\text{event}}| \le 300\text{ seconds (5 minutes)}$$
2. Events with $t_{\text{event}} < t_{\text{server}} - 300$ are rejected as **expired replays**.
3. Events with $t_{\text{event}} > t_{\text{server}} + 300$ are rejected as **future-dated clock anomalies**.
4. Rejected temporal events emit structured audit logs: `WEBHOOK_TIMESTAMP_OUT_OF_BOUNDS`.

---

## 5. Event Monotonicity & Out-of-Order Rules

External providers and network retries can deliver events out of sequence. HavenPay guarantees the following **Monotonic State Invariants**:

```
      Created ────► Pending ────► Settled (Terminal Absorbing)
                         │
                         └──────► Failed  (Terminal Absorbing)
```

### 5.1 Monotonicity Transition Matrix

| Current Invoice State | Inbound Webhook Event | Engine Action | Resulting State | Financial Ledger Impact |
|-----------------------|-----------------------|---------------|-----------------|-------------------------|
| `Pending` | `PaymentSettled` | Post Ledger Entries $\rightarrow$ Mark Settled | `Settled` | $\Delta\text{Ledger} = \text{Amount}$ (User Liability + Fee) |
| `Settled` | `PaymentSettled` (Duplicate) | Acknowledge `200 OK` (Idempotent no-op) | `Settled` | $\Delta\text{Ledger} = 0$ (No double-credit) |
| `Settled` | `PaymentPending` (Delayed) | Ignore obsolete event $\rightarrow$ `200 OK` | `Settled` | $\Delta\text{Ledger} = 0$ (State never regresses) |
| `Failed` | `PaymentSettled` (Late Arrival) | Reject $\rightarrow$ Route to Compliance DLQ | `Failed` | $\Delta\text{Ledger} = 0$ (Terminal state lock) |
| *(Unmapped)* | `PaymentSettled` (Foreign Hash) | Reject $\rightarrow$ Safe `200 OK` / Audit Log | *(None)* | $\Delta\text{Ledger} = 0$ (Zero balance mutation) |

---

## 6. Resource & Invoice Binding Invariants

1. **Hash Registration**:
   Every incoming payment event must reference a `payment_hash` that was pre-generated by HavenPay. Unmapped hashes are dropped with zero ledger mutation ($\Delta\text{Ledger} = 0$).
2. **Exact Monetary Match**:
   The `amount_msat` reported in the webhook must match the registered invoice amount exactly. Discrepancies trigger a `WEBHOOK_AMOUNT_MISMATCH` security violation and freeze automatic settlement.

---

## 7. Retries, Idempotency & Dead-Letter Queue (DLQ)

1. **Partner Retry Policy**:
   Partners should retry unacknowledged webhooks with exponential backoff:
   - Initial interval: $2\text{ s}$
   - Backoff multiplier: $2.0$
   - Maximum interval: $300\text{ s}$
   - Maximum attempts: $8$
2. **HavenPay Idempotency Cache**:
   HavenPay retains processed `X-HavenPay-Event-Id` records for **72 hours**. Repeated submissions with the same Event ID return the original cached response with `200 OK` and zero ledger mutation.
3. **Dead-Letter Queue (DLQ)**:
   If a webhook fails due to internal processing errors (e.g. database transient failure) after all retries, the payload is persisted to an append-only, tamper-evident Dead-Letter Queue table (`webhook_dead_letter_queue`) and triggers a **P1 SRE On-Call Alert**.

---

## 8. Security Audit & Telemetry Specification

All webhook interactions generate structured telemetry events adhering to OpenTelemetry standards:

```json
{
  "event_type": "WEBHOOK_PROCESSED",
  "provider": "alby_hub",
  "event_id": "550e8400-e29b-41d4-a716-446655440000",
  "payment_hash": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
  "amount_sats": 100000,
  "fee_sats": 1000,
  "user_id": "9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d",
  "status": "SETTLED",
  "latency_ms": 12,
  "timestamp": "2026-08-14T15:56:00Z"
}
```

Any cryptographic failure, timestamp violation, or foreign hash spoof emits a high-priority security alert:
- `WEBHOOK_SIGNATURE_MISMATCH`
- `WEBHOOK_TIMESTAMP_EXPIRED`
- `WEBHOOK_UNMAPPED_RESOURCE`
- `WEBHOOK_AMOUNT_TAMPERING`
