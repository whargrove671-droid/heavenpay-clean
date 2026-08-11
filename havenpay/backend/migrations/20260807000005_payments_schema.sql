-- Copyright (c) 2026 HavenPay Technologies Limited

-- HavenPay Payments & Lightning Network Schema — Phase 4
-- Migration: 20260807000005_payments_schema

CREATE TABLE IF NOT EXISTS invoices (
    id              UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    user_id         UUID NOT NULL REFERENCES users(id),
    payment_hash    VARCHAR(64) NOT NULL UNIQUE,
    bolt11          TEXT NOT NULL,
    amount_msat     BIGINT NOT NULL CHECK (amount_msat > 0),
    status          VARCHAR(32) NOT NULL CHECK (status IN ('pending', 'settled', 'expired', 'cancelled')),
    description     TEXT NOT NULL,
    expires_at      TIMESTAMPTZ NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    settled_at      TIMESTAMPTZ
);

CREATE INDEX idx_invoices_user_id ON invoices(user_id);
CREATE INDEX idx_invoices_payment_hash ON invoices(payment_hash);
CREATE INDEX idx_invoices_status ON invoices(status);

CREATE TABLE IF NOT EXISTS payments (
    id              UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    user_id         UUID NOT NULL REFERENCES users(id),
    payment_hash    VARCHAR(64) NOT NULL,
    preimage        VARCHAR(64),
    amount_msat     BIGINT NOT NULL CHECK (amount_msat > 0),
    fee_msat        BIGINT NOT NULL DEFAULT 0 CHECK (fee_msat >= 0),
    status          VARCHAR(32) NOT NULL CHECK (status IN ('pending', 'succeeded', 'failed')),
    failure_reason  TEXT,
    idempotency_key UUID UNIQUE NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_payments_user_id ON payments(user_id);
CREATE INDEX idx_payments_idempotency_key ON payments(idempotency_key);
CREATE INDEX idx_payments_payment_hash ON payments(payment_hash);

COMMENT ON TABLE invoices IS 'Lightning deposit invoices (inbound). Status tracked from creation through settlement or expiry.';
COMMENT ON TABLE payments IS 'Lightning outbound payments. Identified idempotently to prevent double payouts.';