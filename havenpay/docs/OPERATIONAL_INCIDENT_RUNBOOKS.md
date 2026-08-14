# HavenPay Operational Incident Runbooks

**Version:** 1.0.0  
**Status:** Canonical SRE Standard  
**Target Audience:** Site Reliability Engineers (SRE), Incident Commanders (IC), Compliance Officers, Security Operations Center (SOC)

---

## 1. Overview & Operational Principles

These incident runbooks establish mandatory diagnostic, containment, and remediation protocols for HavenPay production alerts. 

```
 ┌────────────────────────────────────────────────────────────────────────┐
 │                      Core Operational Imperative                       │
 ├────────────────────────────────────────────────────────────────────────┤
 │ 1. Containment Precedes Convenience: In financial anomalies, protect   │
 │    customer balances and ledger integrity first.                       │
 │ 2. Zero Automated Balancing: Never synthesize funds or auto-adjust a  │
 │    discrepancy to force metrics to zero.                               │
 │ 3. Full Auditability: Every manual corrective action requires dual-     │
 │    compliance authorization and is permanently recorded in the ledger. │
 └────────────────────────────────────────────────────────────────────────┘
```

---

## 2. P1 Critical Incident Runbooks

### P1-01: `LedgerSolvencyVarianceDetected`

**Severity:** P1 — Critical (Page On-Call Immediately)  
**Alert Expression:** `havenpay_ledger_variance_sats != 0`  
**Meaning:** The global double-entry accounting equation has failed:
$$\text{Total Assets} \neq \text{Total Liabilities} + \text{Total Reserved} + \text{Total Revenue}$$

#### Immediate Containment Actions (< 2 Minutes)
1. **Freeze Outbound Payment Processing**:
   Immediately lock outbound payments to prevent potential double-spending:
   ```bash
   curl -X POST https://api.havenpay.io/v1/admin/payments/freeze-outbound \
     -H "Authorization: Bearer <ADMIN_SESSION_TOKEN>" \
     -d '{"reason": "P1-01 Solvency Variance Detected", "duration_minutes": 60}'
   ```
2. **Execute Diagnostic Reconciliation Audit**:
   ```bash
   curl -X GET https://api.havenpay.io/v1/ledger/reconcile \
     -H "Authorization: Bearer <ADMIN_SESSION_TOKEN>"
   ```

#### 🚫 Strict Operational Prohibitions ("What MUST NOT Be Done")
- **NEVER** deploy automated scripts or balancing entries that synthesize funds to make variance return to zero.
- **NEVER** edit, truncate, or delete rows from the immutable `journal_entries` or `balance_lines` tables.
- **NEVER** unfreeze outbound payments until the root cause is identified and mathematically reconciled.

#### Remediation & Recovery Procedure
1. Identify the unbalancing journal sequence number from the reconciliation report.
2. Cross-reference the sequence against provider settlement logs and database WAL entries.
3. If an orphaned reservation or incorrect line is identified, author a formal **Corrective Journal Entry**.
4. Corrective entries require **dual-authorization (2-of-2 compliance sign-off)**.
5. Re-run `/v1/ledger/reconcile` $\rightarrow$ Confirm $\text{Variance} \equiv 0$.
6. Unfreeze outbound payments and publish incident post-mortem.

---

### P1-02: `ReconciliationStalled`

**Severity:** P1 — Critical  
**Alert Expression:** `(time() - havenpay_reconciliation_last_success_timestamp) > 86400`  
**Meaning:** The automated platform-wide double-entry solvency audit has not completed in $> 24\text{ hours}$.

#### Diagnostic & Remediation Actions
1. Inspect background worker logs:
   ```bash
   kubectl logs -l app=havenpay-worker -n havenpay --tail=200
   ```
2. Check for database deadlocks or long-running transactions blocking projection scans:
   ```sql
   SELECT pid, now() - query_start AS duration, query 
   FROM pg_stat_activity 
   WHERE state != 'idle' AND (now() - query_start) > interval '5 minutes';
   ```
3. Manually trigger the reconciliation audit job:
   ```bash
   curl -X POST https://api.havenpay.io/v1/admin/ledger/reconcile/trigger \
     -H "Authorization: Bearer <ADMIN_SESSION_TOKEN>"
   ```
4. Verify metric `havenpay_reconciliation_last_success_timestamp` updates to current epoch.

---

### P1-03: `DeadLetterQueueNotEmpty`

**Severity:** P1 — Critical  
**Alert Expression:** `havenpay_dead_letter_queue_size > 0`  
**Meaning:** Inbound financial webhooks have exhausted all retry attempts and failed to process.

#### Diagnostic & Remediation Actions
1. Query DLQ records:
   ```bash
   curl -X GET https://api.havenpay.io/v1/admin/webhooks/dlq \
     -H "Authorization: Bearer <ADMIN_SESSION_TOKEN>"
   ```
2. Review failure reason (e.g. database disconnect, unmapped resource, schema mismatch).
3. If the failure was transient and the database is healthy, replay the DLQ payload:
   ```bash
   curl -X POST https://api.havenpay.io/v1/admin/webhooks/dlq/<EVENT_ID>/replay \
     -H "Authorization: Bearer <ADMIN_SESSION_TOKEN>"
   ```
4. Verify DLQ size returns to `0` satoshis / records.

---

### P1-04: `DatabasePoolExhaustion`

**Severity:** P1 — Critical  
**Alert Expression:** `havenpay_database_pool_idle == 0 AND havenpay_database_pool_active == max`  
**Meaning:** API server cannot acquire database connections; incoming traffic will receive `503 Service Unavailable`.

#### Diagnostic & Remediation Actions
1. Identify connection hogs in PostgreSQL:
   ```sql
   SELECT client_addr, count(*) FROM pg_stat_activity GROUP BY client_addr;
   ```
2. Terminate orphaned backend connections if needed:
   ```sql
   SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE state = 'idle in transaction' AND state_change < now() - interval '2 minutes';
   ```
3. Scale database connection pool or replica count via Kubernetes ConfigMap.

---

## 3. P2 Warning Incident Runbooks

### P2-01: `PaymentStuckInPending`

**Severity:** P2 — Warning  
**Alert Expression:** `havenpay_payments_stuck_pending > 0`  
**Meaning:** An outbound payment has remained in `Pending` reservation status for $> 10\text{ minutes}$ without LSP settlement or failure notice.

#### Diagnostic & Remediation Actions
1. Query payment status and lookup payment hash on upstream LSP node:
   ```bash
   curl -X GET https://api.havenpay.io/v1/admin/payments/<PAYMENT_ID>/lsp-status \
     -H "Authorization: Bearer <ADMIN_SESSION_TOKEN>"
   ```
2. **If LSP reports Definitive Failure**: Trigger administrative release to restore reserved funds to user:
   ```bash
   curl -X POST https://api.havenpay.io/v1/admin/payments/<PAYMENT_ID>/resolve-failure \
     -H "Authorization: Bearer <ADMIN_SESSION_TOKEN>"
   ```
3. **If LSP reports Settlement**: Trigger settlement webhook replay to mark completed and post fee lines.
4. **If LSP outcome remains Ambiguous**: Retain reservation and escalate to LSP support desk.

---

### P2-02: `ProviderAmbiguousTimeoutSpike`

**Severity:** P2 — Warning  
**Alert Expression:** `rate(havenpay_provider_error_total{failure_class="ambiguous_timeout"}[5m]) > 0.05`  
**Meaning:** Outbound Lightning payments are timing out at the LSP gateway without confirmation.

#### Actions
1. Check LSP node latency and peer connection status.
2. Verify local internet gateway connectivity.
3. If primary LSP gateway is degraded, switch active provider adapter to standby LSP (e.g. Alby Hub $\rightarrow$ Voltage) in accordance with Operational Drill 4.
