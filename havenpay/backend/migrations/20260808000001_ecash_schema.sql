-- HavenPay Ecash Mint Schema — Cashu Integration
-- Migration: 20260808000001_ecash_schema

CREATE TABLE IF NOT EXISTS ecash_keysets (
    id          VARCHAR(16) PRIMARY KEY,
    unit        VARCHAR(8) NOT NULL DEFAULT 'sat',
    active      BOOLEAN NOT NULL DEFAULT true,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at  TIMESTAMPTZ
);

CREATE TABLE IF NOT EXISTS ecash_spent_secrets (
    secret      VARCHAR(512) PRIMARY KEY,
    keyset_id   VARCHAR(16) NOT NULL REFERENCES ecash_keysets(id),
    amount      BIGINT NOT NULL CHECK (amount > 0),
    spent_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_ecash_spent_secrets_keyset ON ecash_spent_secrets(keyset_id);

CREATE TABLE IF NOT EXISTS ecash_mint_quotes (
    id              UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    amount_sats     BIGINT NOT NULL CHECK (amount_sats > 0),
    fee_sats        BIGINT NOT NULL CHECK (fee_sats >= 0),
    net_sats        BIGINT NOT NULL CHECK (net_sats > 0),
    payment_hash    VARCHAR(64) NOT NULL UNIQUE,
    bolt11          TEXT NOT NULL,
    state           VARCHAR(16) NOT NULL CHECK (state IN ('pending', 'paid', 'issued')),
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at      TIMESTAMPTZ NOT NULL
);

CREATE INDEX idx_ecash_mint_quotes_state ON ecash_mint_quotes(state);
CREATE INDEX idx_ecash_mint_quotes_hash ON ecash_mint_quotes(payment_hash);

CREATE TABLE IF NOT EXISTS ecash_melt_quotes (
    id                  UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    amount_sats         BIGINT NOT NULL CHECK (amount_sats > 0),
    fee_reserve_sats    BIGINT NOT NULL CHECK (fee_reserve_sats >= 0),
    bolt11              TEXT NOT NULL,
    state               VARCHAR(16) NOT NULL CHECK (state IN ('pending', 'paid', 'failed')),
    payment_preimage    VARCHAR(64),
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at          TIMESTAMPTZ NOT NULL
);

CREATE INDEX idx_ecash_melt_quotes_state ON ecash_melt_quotes(state);

-- System ledger account for ecash token liabilities
INSERT INTO accounts (code, name, type, currency) VALUES
    ('2010', 'Ecash Token Liability', 'liability', 'SAT')
ON CONFLICT (code) DO NOTHING;

COMMENT ON TABLE ecash_spent_secrets IS 'Append-only double-spend prevention database for Chaumian ecash tokens.';
COMMENT ON TABLE ecash_mint_quotes IS 'Ecash deposit quote lifecycle (Lightning deposit -> blind ecash tokens).';
COMMENT ON TABLE ecash_melt_quotes IS 'Ecash withdrawal quote lifecycle (burn ecash tokens -> Lightning payout).';
