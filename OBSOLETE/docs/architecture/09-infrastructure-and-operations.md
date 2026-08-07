# Chunk 9 — Infrastructure, Deployment and Operations

Deploy independently versioned, minimal, non-root containers with health checks and read-only filesystems where practical. Kubernetes separates production, staging, development, monitoring, and security namespaces. An ingress/load balancer routes to stateless API and worker pods; PostgreSQL, Redis, Lightning infrastructure, and monitoring have explicit operational boundaries.

Use TLS externally, encrypted internal traffic where supported, network policies, restricted admin interfaces, external secrets management, and regular rotation. Scale stateless services by resource use, latency, and queue depth. Collect API latency, errors, database health, queue depth, payment success, authentication failures, and resource metrics; centralise structured logs without secrets/PII; alert on outages, high errors, backup failure, certificates, disk, and exhaustion.

Define infrastructure declaratively and version it. CI/CD runs checkout, static analysis, tests, builds, scans, staging deployment, smoke tests, production approval, deployment, and verification. Back up database, configuration, audit logs, and definitions encrypted; rehearse restoration, rollback, node replacement, and disaster recovery. Maintain runbooks for migrations, incidents, scaling, secret rotation, restoration, and certificate renewal.
