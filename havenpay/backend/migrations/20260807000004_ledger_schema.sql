-- Copyright (c) 2026 HavenPay Technologies Limited

-- HavenPay Accounting Ledger Schema — Phase 3
-- Migration: 20260807000004_ledger_schema

CREATE TABLE IF NOT EXISTS accounts (
    id          UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    code        VARCHAR(64) NOT NULL UNIQUE,
    name        VARCHAR(255) NOT NULL,
    type        VARCHAR(32) NOT NULL CHECK (type IN ('asset', 'liability', 'equity', 'revenue', 'expense')),
    currency    VARCHAR(8) NOT NULL DEFAULT 'SAT',
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_accounts_code ON accounts(code);

CREATE TABLE IF NOT EXISTS journal_entries (
    id              UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    idempotency_key UUID UNIQUE NOT NULL,
    description     TEXT NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_journal_entries_idempotency_key ON journal_entries(idempotency_key);

CREATE TABLE IF NOT EXISTS entry_lines (
    id              UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    entry_id        UUID NOT NULL REFERENCES journal_entries(id) ON DELETE CASCADE,
    account_id      UUID NOT NULL REFERENCES accounts(id),
    direction       VARCHAR(8) NOT NULL CHECK (direction IN ('debit', 'credit')),
    amount_minor    BIGINT NOT NULL CHECK (amount_minor > 0),
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_entry_lines_entry_id ON entry_lines(entry_id);
CREATE INDEX idx_entry_lines_account_id ON entry_lines(account_id);

COMMENT ON TABLE accounts IS 'Ledger chart of accounts. Immutable double-entry foundation.';
COMMENT ON TABLE journal_entries IS 'Immutable transaction headers. Identified idempotently.';
COMMENT ON TABLE entry_lines IS 'Individual transaction legs (debits and credits). SUM(debit) must equal SUM(credit).';

-- =========================================================================
-- Seed System Accounts
-- =========================================================================
INSERT INTO accounts (code, name, type, currency) VALUES
    ('1000', 'Lightning Node Liquidity', 'asset', 'SAT'),
    ('1010', 'Escrow Pool', 'asset', 'SAT'),
    ('2000', 'User Deposit Balances', 'liability', 'SAT'),
    ('4000', 'Platform Fee Revenue 1%', 'revenue', 'SAT'),
    ('5000', 'Network Routing Fees', 'expense', 'SAT')
ON CONFLICT (code) DO NOTHING;