# ADR 0004: HTTP Idempotency Middleware & Request Signatures

## Status
Accepted

## Context
Network timeouts, client retries, and race conditions in financial payment APIs can result in duplicate payments or journal postings if requests are executed multiple times.

## Decision
We implement a dedicated Axum idempotency middleware in `havenpay_api::middleware::idempotency`:
1. **Idempotency Key Extraction**: Mutating requests (`POST`, `PUT`, `PATCH`) inspect the `Idempotency-Key` header (UUID).
2. **Composite Signature Hashing**: A composite SHA-256 hash is generated over `HTTP Method + Request Path + Request Body` (+ optional authenticated User ID) to prevent key reuse across different endpoints or request payloads.
3. **Lock & Cached Response Storage**:
   - On first invocation: A placeholder lock row is acquired in PostgreSQL. Upon completion, response status code and JSON payload are cached for 24 hours.
   - On retry with identical key & signature: The cached response is returned immediately with `X-Idempotent-Replayed: true` header without invoking downstream domain handlers.
   - On key conflict (same key, different signature): Returns HTTP 422 Unprocessable Entity.

## Consequences
- **Positive**: Strict client retry safety, elimination of duplicate payments, transparent API semantics matching industry standards (Stripe/Payment APIs).
- **Negative**: Adds database lock lookups on mutating API endpoints.
