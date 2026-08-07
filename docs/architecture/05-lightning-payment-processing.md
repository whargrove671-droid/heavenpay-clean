# Chunk 5 — Lightning Payment Processing

Integrate Core Lightning or LND behind a provider abstraction so node implementation can change without rewriting domain logic. Limit node credentials and network access. Support validated invoice creation, QR rendering, payment initiation where legally appropriate, status retrieval, expiration, and signed/traceable receipts.

Model payment states explicitly: created, pending, settled, failed, expired, and cancelled/reversed where the business model permits. Persist a unique payment reference and idempotency key before contacting the node. Consume node events durably, deduplicate them, then post a single database transaction that records settlement and balanced ledger effects. Reconcile node and internal state after restarts or notification loss.

Make all retry paths safe. Monitor node connectivity, liquidity/capacity, pending and failed payments, settlement timing, and reconciliation discrepancies. Test invoice validation, transitions, duplicate events, node integration, end-to-end settlement, expiry, and interrupted-service recovery. Do not add transaction-obfuscation, sanctions-evasion, or law-enforcement-evasion functionality.
