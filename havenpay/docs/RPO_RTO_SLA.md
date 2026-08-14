# HavenPay Production Disaster Recovery SLA & Operational Architecture

**Version:** 1.1.0  
**Status:** Canonical SRE Standard  
**Target Audience:** Site Reliability Engineers (SRE), Compliance Officers, Institutional Partners

---

## 1. Executive Summary & Recovery Targets

HavenPay specifies formal recovery objectives and data durability standards to ensure financial sovereignty and zero balance loss under catastrophic failure scenarios.

```
┌────────────────────────────────────────────────────────────────────────────────────────┐
│                               Production Recovery Targets                              │
├────────────────────────────────────────────────────────────────────────────────────────┤
│ • Target RPO: 0 Seconds (Committed Transactions; subject to replication quorum)        │
│ • Target RTO: < 15 Minutes (Clean-Host Deployment to Payment Ready)                    │
│ • Double-Entry Solvency Variance: Strictly 0 (Variance == 0 post-recovery)            │
│ • Backup Data Encryption:         AES-256-GCM at rest + Envelope KMS Key Management   │
│ • Long-Term Archive Retention:    7 Years (WORM Compliance Storage)                   │
└────────────────────────────────────────────────────────────────────────────────────────┘
```

---

## 2. Qualified Recovery Objectives (RPO & RTO)

### 2.1 Target RPO: 0 Seconds for Committed Transactions
- **Architectural Property**: For all committed double-entry journal transactions, the Target RPO is **0 seconds**, subject to the availability and quorum assumptions of synchronous WAL streaming and multi-AZ transactional replication.
- **Enforcement Mechanisms & Assumptions**:
  1. **Synchronous Write-Ahead Logging (WAL)**: Transactions are acknowledged only after synchronous replication to at least one hot-standby node across separate Availability Zones.
  2. **Transactional Outbox Co-Location**: CQRS ledger events are committed within the exact same database transaction boundary as account balance lines.
  3. **Continuous WAL Archiving**: Real-time WAL segment streaming to geo-redundant, cross-region object storage.
- **Boundary Condition**: In the event of catastrophic multi-region simultaneous datacenter destruction before WAL sync, data loss is bounded by the asynchronous object storage streaming buffer ($< 1.0\text{ s}$).

### 2.2 Target RTO: < 15 Minutes
- **Operational Property**: The target duration between disaster declaration and restoration of live payment processing is **< 15 minutes**, as demonstrated by automated clean-host disaster recovery rehearsals under the documented deployment runbooks.
- **Milestone Breakdown**:
  1. **T + 00:00 to T + 03:00**: Disaster declaration & clean-host infrastructure provisioning (Terraform / Helm).
  2. **T + 03:00 to T + 08:00**: Point-in-Time Database restore & migration integrity check (`sqlx migrate run`).
  3. **T + 08:00 to T + 11:00**: Projection rebuild & double-entry event store replay ($1 \dots N$).
  4. **T + 11:00 to T + 13:00**: Automated Double-Entry Solvency Audit ($\text{Variance} \equiv 0$).
  5. **T + 13:00 to T + 15:00**: DNS / BGP Anycast ingress cutover and post-recovery test payment execution.

---

## 3. Data Durability & Backup Hierarchy

```
  ┌─────────────────────────────────────────────────────────────────────────────────┐
  │                           Data Protection Cadence                               │
  ├──────────────────────────────────┬──────────────────────┬───────────────────────┤
  │ Tier                             │ Cadence              │ Storage Location      │
  ├──────────────────────────────────┼──────────────────────┼───────────────────────┤
  │ Continuous WAL Stream            │ Real-time (< 1s lag) │ Multi-region S3 / GCS │
  │ Incremental Snapshot             │ Hourly               │ Encrypted EBS / NVMe  │
  │ Full Database Logical Dump       │ Daily (00:00 UTC)    │ Multi-region S3 / GCS │
  │ Cold Compliance Archive (WORM)   │ Monthly Snapshot     │ AWS S3 Glacier Vault  │
  └──────────────────────────────────┴──────────────────────┴───────────────────────┘
```

### 3.1 Retention Policy
- **Hot Tier (Point-in-Time Recovery)**: 30 days of continuous WAL archives allowing point-in-time restore to any second within the past month.
- **Cold Tier (Regulatory Compliance)**: Monthly cryptographic snapshots retained for **7 years** in Write-Once-Read-Many (WORM) immutable object storage.

---

## 4. Cryptographic Security & Access Controls

### 4.1 Encryption Standards
1. **At-Rest Encryption**: All database backups, snapshots, and WAL archives are encrypted using **AES-256-GCM**.
2. **Envelope Encryption**: Data Encryption Keys (DEKs) are wrapped with asymmetric Key Encryption Keys (KEKs) managed in an air-gapped Cloud KMS or Hardware Security Module (HSM).
3. **Key Rotation**: KMS Master Keys undergo automatic annual rotation.

### 4.2 Dual-Custody Access Control (2-of-3 Quorum)
Decryption of production backup snapshots requires dual-authorization:
- No single engineer or administrator possesses the cryptographic keys to unilaterally decrypt production financial data.
- Restore decryption requires approval from at least **two authorized Security Officers** using multi-party WebAuthn signatures.

---

## 5. Network Failover & DNS Orchestration

1. **Anycast Routing & Global Load Balancing**:
   - Ingress traffic is managed via Cloudflare / AWS Route53 Anycast routing with continuous health checks (`GET /ready`).
   - If the primary cluster fails 3 consecutive health probes (15-second threshold), Anycast automatically diverts traffic to the standby disaster recovery cluster.
2. **TLS Certificate Continuity**:
   - Automated zero-downtime certificate renewal via ACME / Let's Encrypt.
   - Pre-provisioned wildcard certificates stored in secure Secrets Manager for instantaneous binding on clean recovery hosts.

---

## 6. SRE Incident Command RACI Matrix

| Role | Responsibility | Primary Contact |
|------|----------------|-----------------|
| **Incident Commander (IC)** | Declares disaster, coordinates timeline, authorizes DNS cutover | VP of Engineering |
| **SRE Lead** | Provisions clean-host infrastructure, executes backup restoration | Lead DevOps Engineer |
| **Solvency Auditor** | Validates double-entry reconciliation ($\text{Variance} == 0$) before traffic release | Compliance Officer |
| **Communications Lead** | Dispatches status updates to partner LSPs and ramp operators | Operations Lead |
