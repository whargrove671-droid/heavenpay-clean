# ADR 0002: Transactional Outbox Pattern & Dead-Letter Queue

## Status
Accepted

## Context
When domain state changes (e.g., posting a journal entry or settling a payment), down-stream services and read models must be notified via events. Dual writes (writing to SQL database and directly emitting to a message broker in an API request) fail if the broker is unavailable, leading to state drift between database and event stream.

## Decision
We implement the Transactional Outbox pattern:
1. **Atomic Outbox Writes**: Domain events are persisted into the `outbox_events` table inside the *same* database transaction as the business operation.
2. **Background Publisher**: An asynchronous Tokio background task (`OutboxPublisher`) polls pending rows using `FOR UPDATE SKIP LOCKED` to prevent lock contention across multi-node API deployments.
3. **Exponential Backoff & DLQ**: On publication failure, the event retry count is incremented with exponential backoff. Upon reaching `max_retries` (default 5), the event transitions to `dead_letter` for operator inspection and alerting.

## Consequences
- **Positive**: Guaranteed at-least-once event delivery without dual-write inconsistency; resilience against temporary message transport outages.
- **Negative**: Adds minor database storage overhead for outbox rows until published; consumers must handle duplicate events idempotently.
