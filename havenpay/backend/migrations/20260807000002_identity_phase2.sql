-- Copyright (c) 2026 HavenPay Technologies Limited

-- HavenPay Identity — Phase 2 Schema
-- Migration: 20260807000002_identity_phase2
--
-- Extends Phase 1 stub tables with full identity columns:
--   - users:   display_name, status constraint, roles, mfa_method
--   - devices: public_key_cbor, aaguid, attestation_fmt, last_used_at
--   - sessions: refresh_token_hash, ip_address, user_agent
--   + new: webauthn_credentials
--
-- IMPORTANT: Append-only by convention. Never UPDATE or DELETE.

-- =========================================================================
-- Extend users table
-- =========================================================================
ALTER TABLE users
    ADD COLUMN IF NOT EXISTS display_name    VARCHAR(64),
    ADD COLUMN IF NOT EXISTS roles           JSONB NOT NULL DEFAULT '[]',
    ADD COLUMN IF NOT EXISTS mfa_method      VARCHAR(32);

-- Enforce valid status values.
ALTER TABLE users
    DROP CONSTRAINT IF EXISTS users_status_check;
ALTER TABLE users
    ADD CONSTRAINT users_status_check
    CHECK (status IN ('pending', 'active', 'suspended', 'deleted'));

COMMENT ON COLUMN users.display_name IS 'Pseudonymous display name chosen by the user at registration. Not required to be unique.';
COMMENT ON COLUMN users.roles        IS 'JSONB array of role strings, e.g. ["user", "admin"].';
COMMENT ON COLUMN users.mfa_method   IS 'Optional secondary factor. NULL = passkey only. Reserved for Phase 3+.';

-- =========================================================================
-- Extend devices table
-- =========================================================================
ALTER TABLE devices
    ADD COLUMN IF NOT EXISTS public_key_cbor BYTEA,
    ADD COLUMN IF NOT EXISTS aaguid          TEXT,
    ADD COLUMN IF NOT EXISTS attestation_fmt TEXT NOT NULL DEFAULT 'none',
    ADD COLUMN IF NOT EXISTS last_used_at    TIMESTAMPTZ;

COMMENT ON COLUMN devices.public_key_cbor IS 'COSE-encoded public key from WebAuthn registration (CBOR bytes).';
COMMENT ON COLUMN devices.aaguid          IS 'Authenticator Attestation GUID identifying the authenticator model.';
COMMENT ON COLUMN devices.attestation_fmt IS 'WebAuthn attestation statement format: none, packed, tpm, etc.';
COMMENT ON COLUMN devices.last_used_at    IS 'Timestamp of the most recent successful assertion using this device.';

-- Enforce valid device status values.
ALTER TABLE devices
    DROP CONSTRAINT IF EXISTS devices_status_check;
ALTER TABLE devices
    ADD CONSTRAINT devices_status_check
    CHECK (status IN ('pending', 'active', 'revoked'));

-- =========================================================================
-- Extend sessions table
-- =========================================================================
ALTER TABLE sessions
    ADD COLUMN IF NOT EXISTS refresh_token_hash TEXT UNIQUE,
    ADD COLUMN IF NOT EXISTS ip_address          INET,
    ADD COLUMN IF NOT EXISTS user_agent          TEXT;

COMMENT ON COLUMN sessions.refresh_token_hash IS 'SHA-256 hash of the opaque refresh token. Never store the raw token.';
COMMENT ON COLUMN sessions.ip_address         IS 'Client IP address at session creation time.';
COMMENT ON COLUMN sessions.user_agent         IS 'User-Agent header value at session creation time.';

-- =========================================================================
-- WebAuthn Credentials
-- =========================================================================
-- Stores one credential per registered authenticator.
-- A user may have multiple credentials (multiple devices / passkeys).
CREATE TABLE IF NOT EXISTS webauthn_credentials (
    id                  UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    user_id             UUID NOT NULL REFERENCES users(id),
    device_id           UUID REFERENCES devices(id),

    -- WebAuthn credential ID (base64url-encoded bytes, as produced by the authenticator)
    credential_id       TEXT NOT NULL UNIQUE,

    -- COSE-encoded public key (CBOR bytes stored as base64)
    public_key          TEXT NOT NULL,

    -- Signature counter — must be strictly increasing to detect clones
    sign_count          BIGINT NOT NULL DEFAULT 0,

    -- Credential creation metadata
    aaguid              TEXT,
    attestation_fmt     TEXT NOT NULL DEFAULT 'none',
    transports          JSONB,          -- e.g. ["internal", "usb"]
    backup_eligible     BOOLEAN NOT NULL DEFAULT false,
    backup_state        BOOLEAN NOT NULL DEFAULT false,

    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_used_at        TIMESTAMPTZ
);

CREATE INDEX idx_webauthn_credentials_user_id      ON webauthn_credentials(user_id);
CREATE INDEX idx_webauthn_credentials_credential_id ON webauthn_credentials(credential_id);

COMMENT ON TABLE  webauthn_credentials IS 'WebAuthn passkey credentials. One row per registered authenticator per user.';
COMMENT ON COLUMN webauthn_credentials.sign_count IS 'Must increase on each successful assertion. A decrease indicates a cloned authenticator.';

-- =========================================================================
-- WebAuthn Challenges (ephemeral — pruned by background job)
-- =========================================================================
-- Stores pending registration/authentication challenges keyed by a session
-- or pre-session identifier. Rows are short-lived (TTL: 5 minutes).
CREATE TABLE IF NOT EXISTS webauthn_challenges (
    id          UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    user_id     UUID REFERENCES users(id),   -- NULL for first-factor (pre-user) challenges
    kind        VARCHAR(16) NOT NULL,          -- 'registration' | 'authentication'
    challenge   TEXT NOT NULL,                -- base64url-encoded random challenge bytes
    expires_at  TIMESTAMPTZ NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_webauthn_challenges_expires_at ON webauthn_challenges(expires_at);

COMMENT ON TABLE webauthn_challenges IS 'Ephemeral WebAuthn challenge nonces. Pruned after expiry. Never reuse a challenge.';