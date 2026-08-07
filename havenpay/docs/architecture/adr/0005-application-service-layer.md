# ADR 0005: Application Service Layer Architecture

## Status
Accepted

## Context
As backend capabilities expand across Ledger, Payments, Identity, and Treasury, mixing HTTP request parsing, transaction management, event publishing, and logging inside Axum request handlers leads to fat controllers, code duplication, and poor unit testability.

## Decision
We enforce a strict layered architecture pattern across all HavenPay backend microservices:
```text
HTTP Handlers (Axum)
       │
       ▼
Application Services (e.g. LedgerService, PaymentService)
       │
       ▼
Domain Entities & Pure Rules (e.g. JournalEntry, Account, Money)
       │
       ▼
Repository Traits (e.g. EntryRepository, AccountRepository)
       │
       ▼
Database Storage (PostgreSQL via SQLx)
```

1. **Responsibility of HTTP Layer**: Axum handlers extract HTTP headers/JSON bodies, validate request DTOs, invoke application services, and format response DTOs.
2. **Responsibility of Application Service**: Manages transaction boundaries, coordinates repositories, writes outbox events, instruments tracing spans, and enforces cross-aggregate orchestration.
3. **Responsibility of Domain Layer**: Pure domain logic, invariants, and calculations free of async code or database dependencies.

## Consequences
- **Positive**: Clean separation of concerns, testable application workflows without HTTP boilerplate, consistent error propagation.
- **Negative**: Adds explicit application service layer structs and mapping between HTTP DTOs and Domain Models.
