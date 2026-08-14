# HavenPay Production Disaster Recovery SLA & Operational Architecture

**Version:** 1.0.0  
**Status:** Canonical SRE Standard  
**Target Audience:** Site Reliability Engineers (SRE), Compliance Officers, Institutional Partners

---

## 1. Executive Summary & Recovery Objectives

HavenPay enforces strict recovery and data protection objectives to ensure uninterrupted financial sovereignty and zero solvency loss under any catastrophic infrastructure failure.

```
┌────────────────────────────────────────────────────────────────────────────────────────┐
│                               Production Recovery Targets                              │
├────────────────────────────────────────────────────────────────────────────────────────┤
│ • Recovery Point Objective (RPO): 0 Seconds (Zero Committed Transaction Loss)          │
│ • Recovery Time Objective (RTO):  < 15 Minutes (Clean-Host Deployment to Payment Ready)│
│ • Double-Entry Solvency Variance: Strictly 0 (Variance == 0 post-recovery)            │
│ • Backup Data Encryption:         AES-256-GCM at rest + Envelope KMS Key Management   │
│ • Long-Term Archive Retention:    7 Years (WORM Compliance Storage)                   │
└────────────────────────────────────────────────────────────────────────────────────────┘
```

---

## 2. Recovery Objectives (RPO & RTO)

### 2.1 Recovery Point Objective (RPO): 0 Seconds
- **Definition**: The maximum acceptable age of files that must be recovered from backup storage for normal operations to resume.
- **Guarantee**: For all committed double-entry journal transactions, RPO is **strictly 0 seconds**.
- **Enforcement Mechanism**:
  1. Synchronous PostgreSQL Write-Ahead Log (WAL) replication across multi-availability-zone standby nodes.
  2. Transactional outbox pattern: Double-entry events are committed within the same database transaction boundary as account balance mutations.
  3. Continuous real-time WAL archiving to geo-redundant, cross-region object storage.

### 2.2 Recovery Time Objective (RTO): < 15 Minutes
- **Definition**: The maximum acceptable elapsed time between the declaration of a disaster and the restoration of live payment processing.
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
