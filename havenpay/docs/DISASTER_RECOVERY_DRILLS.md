# HavenPay Disaster Recovery & Operational Drills Guide

**Version:** 1.0.0  
**Target Audience:** Site Reliability Engineers (SRE), Platform Administrators, Security Incident Responders

---

## Overview

This runbook outlines emergency recovery procedures and operational drills to restore HavenPay services, verify double-entry ledger solvency, and handle node failover incidents with zero data loss.

---

## Operational Drill 1: Double-Entry Ledger Solvency Reconstruction

**Objective:** Verify that the double-entry accounting ledger remains balanced ($\text{variance} == 0$) following a system restart or database failover.

### Execution Procedure
1. Query the live reconciliation endpoint:
   ```bash
   curl -X GET https://api.havenpay.io/v1/ledger/reconcile \
     -H "Authorization: Bearer <ADMIN_SESSION_TOKEN>"
   ```
2. Verify the JSON response output:
   ```json
   {
     "total_assets": 100000000,
     "total_liabilities": 99000000,
     "total_equity": 0,
     "total_revenue": 1000000,
     "total_expenses": 0,
     "is_balanced": true,
     "variance": 0
   }
   ```
3. If `is_balanced` is `false` or `variance != 0`, immediately escalate to Security Incident Responder and lock outbound payment processing:
   ```bash
   kubectl scale deployment havenpay-api -n havenpay --replicas=0
   ```

---

## Operational Drill 2: Database Backup & Point-in-Time Recovery (PITR)

**Objective:** Restore PostgreSQL database state from automated backups and WAL archives.

### Backup Procedure
Automated daily PostgreSQL dumps are generated via `pg_dump`:
```bash
pg_dump -h postgres.havenpay.svc.cluster.local -U havenpay -F c -b -v -f /backups/havenpay_$(date +%Y%m%d_%H%M%S).dump havenpay_db
```

### Recovery Procedure
1. Create a fresh recovery target database:
   ```sql
   CREATE DATABASE havenpay_recovery;
   ```
2. Restore database dump into recovery target:
   ```bash
   pg_restore -h postgres.havenpay.svc.cluster.local -U havenpay -d havenpay_recovery -v /backups/havenpay_target.dump
   ```
3. Run schema migration integrity check:
   ```bash
   cargo run --bin havenpay-api -- --check-migrations
   ```

---

## Operational Drill 3: Emergency Compromised Session Revocation

**Objective:** Immediately terminate all active sessions for a compromised user account or security breach.

### Procedure
1. Revoke all active sessions for a specific `user_id`:
   ```bash
   curl -X DELETE https://api.havenpay.io/v1/users/<USER_ID>/devices \
     -H "Authorization: Bearer <ADMIN_SESSION_TOKEN>"
   ```
2. Inspect security audit log for compromised actions:
   ```bash
   curl -X GET https://api.havenpay.io/v1/audit-logs \
     -H "Authorization: Bearer <ADMIN_SESSION_TOKEN>"
   ```

---

## Operational Drill 4: Lightning Node Failover Procedure

**Objective:** Transition to standby Lightning Network node in the event of primary node unreachability.

1. Verify primary node health status via `get_node_info`:
   ```bash
   curl -X GET https://api.havenpay.io/v1/payments/history
   ```
2. If primary node fails to respond within 5 seconds, switch active `HAVENPAY__PAYMENTS__NODE_URI` configmap in Kubernetes to standby node endpoint:
   ```bash
   kubectl set env deployment/havenpay-api -n havenpay HAVENPAY__PAYMENTS__NODE_URI="grpc://standby-node.havenpay.svc.cluster.local:10009"
   ```
3. Monitor rollout logs to confirm node connection re-established:
   ```bash
   kubectl logs -f deployment/havenpay-api -n havenpay
   ```

---

## Operational Drill 5: Clean-Host Rebuild & Post-Recovery Solvency Verification

**Objective:** Recover HavenPay financial state onto a completely new, clean host following catastrophic primary host destruction, replay all immutable event logs, verify zero ledger variance, and execute post-recovery transactions.

```
OLD HOST (Destroyed) ──► Backup Dump + Event Log ──► NEW HOST (Deployed) ──► Reconcile ──► Live Payment
```

### Execution Runbook
1. **Provision Fresh Node Infrastructure**:
   Deploy a fresh host with zero developer state using documented Terraform / Kubernetes manifests.
2. **Apply Database Migration DDL**:
   ```bash
   sqlx migrate run
   ```
3. **Restore Backup Snapshot**:
   ```bash
   pg_restore -h <NEW_DB_HOST> -U havenpay -d havenpay_db /backups/latest_production.dump
   ```
4. **Replay Immutable Double-Entry Event Log**:
   Trigger asynchronous projection rebuild across all accounts from event sequence $1 \dots N$:
   ```bash
   curl -X POST https://api.havenpay.io/v1/admin/ledger/replay \
     -H "Authorization: Bearer <ADMIN_SESSION_TOKEN>" \
     -d '{"from_sequence": 1}'
   ```
5. **Execute Solvency & Double-Entry Audit**:
   Verify that $\text{variance} \equiv 0$ and $\sum \text{Debits} \equiv \sum \text{Credits}$:
   ```bash
   curl -X GET https://api.havenpay.io/v1/ledger/reconcile \
     -H "Authorization: Bearer <ADMIN_SESSION_TOKEN>"
   ```
6. **Execute Live Post-Recovery Financial Transaction**:
   Prove the recovered host is fully operational by executing a live deposit, outbound payment, and settlement sequence:
   - Create invoice $\rightarrow$ Settle $\rightarrow$ Verify ledger credit.
   - Outbound payment $\rightarrow$ Reserve $\rightarrow$ Complete with 1% transparent fee.
7. **Verify Audit Trail & Release Traffic**:
   Confirm all DR recovery timestamps and operator actions are logged to the tamper-evident audit store, then switch traffic ingress to the new host.
