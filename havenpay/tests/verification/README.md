# Platform Verification Suite (`tests/verification`)

The Verification Suite executes long-running end-to-end checks to prove internal system consistency across the entire HavenPay platform.

## Scope of Verification
1. **Full Event Replay**: Proves zero state divergence between replayed event streams and live projections.
2. **Projection Rebuild**: Validates cold-start projection rebuilding and snapshot restoration integrity.
3. **Ledger Consistency**: Verifies mathematical double-entry invariants (`SUM(debits) == SUM(credits)`) across multi-account fan-outs and reversal transactions.
4. **Outbox Recovery**: Proves at-least-once event publication without lost events or orphan records.
5. **Reconciliation & Disaster Recovery**: Validates system-wide reconciliation audits under simulated node failures.
