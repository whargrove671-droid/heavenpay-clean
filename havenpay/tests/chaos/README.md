# Chaos & Fault Injection Suite (`tests/chaos`)

Contains fault injection scenarios validating system resilience during infrastructure disruptions.

## Scenarios
- Outbox publisher crashes mid-batch.
- Database connection pool exhaustion.
- Message transport network partitions.
- Poison message payloads in the event bus.
