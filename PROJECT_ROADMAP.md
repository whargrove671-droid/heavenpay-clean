# Project Roadmap

1. **Foundation (weeks 1–3):** monorepo, Rust workspace, local Docker, config, migrations, health checks, CI quality gates, developer documentation.
2. **Identity (weeks 4–6):** user/device/session model, passkeys, optional MFA, RBAC, audit logging, recovery, security tests.
3. **Accounting (weeks 7–9):** chart of accounts, immutable journal, idempotency, balance projection, reconciliation jobs, property tests.
4. **Payments (weeks 10–13):** Lightning adapter, invoice lifecycle, durable event consumer, settlement ledger posting, reconciliation and failure drills.
5. **Treasury/compliance design (weeks 14–16):** transparent fee policy, approval workflows, reporting, legal and regulatory review, operational controls.
6. **Clients (weeks 17–22):** React web and Flutter mobile, passkeys/biometrics, QR, accessible UX, integration and end-to-end tests.
7. **Platform operations (weeks 23–26):** hardened containers, Kubernetes, secrets, observability, backups, IaC, staged CI/CD.
8. **Readiness (weeks 27+):** threat-model review, independent security testing, load/recovery exercises, compliance approval, pilot, controlled release, continuous maintenance.

Each phase is a release gate: requirements, implementation, tests, documentation, threat review, and rollback/recovery evidence must be complete before advancing.
