# ADR 0003: Event Bus Abstraction & Transport Decoupling

## Status
Accepted

## Context
Hardcoding a specific messaging system (e.g. NATS, RabbitMQ, Kafka, AWS SQS) into business services introduces tight coupling, complicating local development, unit testing, and vendor migrations.

## Decision
We define an asynchronous `EventBus` trait in `havenpay_common::event_bus`:
1. **Trait Abstraction**: Business logic publishes `DomainEvent` instances exclusively through `Arc<dyn EventBus>`.
2. **In-Memory Transport for Testing**: `InMemoryEventBus` provides a Tokio channel-backed implementation for local integration testing, single-binary distribution, and fast unit tests.
3. **Pluggable Production Adapters**: External messaging brokers (e.g. NATS JetStream or RabbitMQ) can be introduced by implementing the `EventBus` trait without modifying application or domain code.

## Consequences
- **Positive**: Zero coupling to external message brokers in core application code; simple in-memory execution for testing and local dev.
- **Negative**: Requires maintaining generic event envelope serialisation boundaries across transports.
