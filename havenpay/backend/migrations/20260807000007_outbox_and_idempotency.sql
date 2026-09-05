-- Copyright (c) 2026 HavenPay Technologies Limited

-- HavenPay Foundation Infrastructure — Phase 4
-- Migration: 20260807000007_outbox_and_idempotency
--
-- Creates the transactional outbox, idempotency key store, and
-- persistent append-only event store tables required for reliable
-- financial event processing.

-- =========================================================================
-- 1. Transactional Outbox
-- =========================================================================
-- Every financial database transaction atomically writes an outbox row.
-- A background publisher polls pending rows and publishes them to the
-- event bus, then marks them as published.

CREATE TABLE IF NOT EXISTS outbox_events (
    id              UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    aggregate_id    UUID NOT NULL,
    event_type      VARCHAR(128) NOT NULL,
    payload         JSONB NOT NULL,
    status          VARCHAR(16) NOT NULL DEFAULT 'pending'
                        CHECK (status IN ('pending', 'published', 'failed', 'dead_letter')),
    retry_count     INT NOT NULL DEFAULT 0,
    max_retries     INT NOT NULL DEFAULT 5,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    published_at    TIMESTAMPTZ
);

CREATE INDEX idx_outbox_events_status ON outbox_events(status) WHERE status = 'pending';
CREATE INDEX idx_outbox_events_created_at ON outbox_events(created_at);

COMMENT ON TABLE outbox_events IS
    'Transactional outbox: events written atomically with ledger writes, polled by a background publisher.';

-- =========================================================================
-- 2. Idempotency Key Store
-- =========================================================================
-- Every state-modifying API request carries an Idempotency-Key header.
-- On first execution the response is cached here; subsequent identical
-- requests return the cached response without re-executing handlers.

CREATE TABLE IF NOT EXISTS idempotency_keys (
    key             UUID PRIMARY KEY,
    http_method     VARCHAR(10) NOT NULL DEFAULT 'POST',
    request_path    VARCHAR(512) NOT NULL,
    request_hash    VARCHAR(64) NOT NULL,
    user_id         UUID,
    status_code     SMALLINT NOT NULL,
    response_headers JSONB NOT NULL DEFAULT '{}',
    response_body   JSONB NOT NULL DEFAULT '{}',
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at      TIMESTAMPTZ NOT NULL DEFAULT (now() + INTERVAL '24 hours')
);

CREATE INDEX idx_idempotency_keys_expires_at ON idempotency_keys(expires_at);

COMMENT ON TABLE idempotency_keys IS
    'Caches API responses keyed by Idempotency-Key header to prevent duplicate financial operations.';

-- =========================================================================
-- 3. Persistent Event Store (Append-Only)
-- =========================================================================
-- Every domain event is appended to this immutable log.
-- Event replay reconstructs aggregate state deterministically.
-- sequence_number provides a total ordering across the system.

CREATE TABLE IF NOT EXISTS event_store (
    id              UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    sequence_number BIGSERIAL UNIQUE NOT NULL,
    aggregate_type  VARCHAR(64) NOT NULL,
    aggregate_id    UUID NOT NULL,
    event_type      VARCHAR(128) NOT NULL,
    event_version   INT NOT NULL DEFAULT 1,
    payload         JSONB NOT NULL,
    metadata        JSONB NOT NULL DEFAULT '{}',
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_event_store_aggregate ON event_store(aggregate_type, aggregate_id, sequence_number);
CREATE INDEX idx_event_store_event_type ON event_store(event_type);
CREATE INDEX idx_event_store_created_at ON event_store(created_at);

COMMENT ON TABLE event_store IS
    'Append-only event log. Every domain event is immutable once written. Replay reconstructs state.';

-- =========================================================================
-- 4. Cleanup job helper: remove expired idempotency keys
-- =========================================================================
-- Run periodically via a scheduled task:
--   DELETE FROM idempotency_keys WHERE expires_at < now();