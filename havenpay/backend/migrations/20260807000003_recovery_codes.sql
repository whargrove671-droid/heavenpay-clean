-- Copyright (c) 2026 HavenPay Technologies Limited

-- HavenPay Recovery Codes Schema
-- Migration: 20260807000003_recovery_codes

CREATE TABLE IF NOT EXISTS recovery_codes (
    id          UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    user_id     UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    code_hash   TEXT NOT NULL UNIQUE,
    used_at     TIMESTAMPTZ,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_recovery_codes_user_id ON recovery_codes(user_id);
CREATE INDEX idx_recovery_codes_hash ON recovery_codes(code_hash);

COMMENT ON TABLE recovery_codes IS 'One-time account recovery backup codes. Hashes stored only; invalidated upon use.';