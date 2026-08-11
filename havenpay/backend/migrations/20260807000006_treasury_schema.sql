-- Copyright (c) 2026 HavenPay Technologies Limited

-- HavenPay Treasury, Compliance & Policy Controls Schema — Phase 5
-- Migration: 20260807000006_treasury_schema

CREATE TABLE IF NOT EXISTS policy_rules (
    id                  UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    rule_name           VARCHAR(64) UNIQUE NOT NULL,
    min_amount_msat     BIGINT NOT NULL DEFAULT 0 CHECK (min_amount_msat >= 0),
    max_amount_msat     BIGINT CHECK (max_amount_msat > min_amount_msat),
    fee_basis_points    INT NOT NULL DEFAULT 100 CHECK (fee_basis_points >= 0 AND fee_basis_points <= 10000),
    requires_approval   BOOLEAN NOT NULL DEFAULT false,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS approval_requests (
    id                  UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    requester_id        UUID NOT NULL REFERENCES users(id),
    action_type         VARCHAR(64) NOT NULL,
    payload_json        JSONB NOT NULL,
    required_approvals  INT NOT NULL DEFAULT 2 CHECK (required_approvals > 0),
    current_approvals   INT NOT NULL DEFAULT 0 CHECK (current_approvals >= 0),
    status              VARCHAR(32) NOT NULL CHECK (status IN ('pending', 'approved', 'rejected', 'expired')),
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at          TIMESTAMPTZ NOT NULL
);

CREATE INDEX idx_approval_requests_status ON approval_requests(status);
CREATE INDEX idx_approval_requests_requester ON approval_requests(requester_id);

CREATE TABLE IF NOT EXISTS approval_signatures (
    id          UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    request_id  UUID NOT NULL REFERENCES approval_requests(id) ON DELETE CASCADE,
    admin_id    UUID NOT NULL REFERENCES users(id),
    signed_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT  unique_admin_signature_per_request UNIQUE (request_id, admin_id)
);

-- =========================================================================
-- Seed System Treasury Policy Rules
-- =========================================================================
INSERT INTO policy_rules (rule_name, min_amount_msat, max_amount_msat, fee_basis_points, requires_approval) VALUES
    ('Standard 1% Fee Tier', 0, 1000000000, 100, false),
    ('High-Value Payout Approval Threshold', 1000000000, NULL, 50, true)
ON CONFLICT (rule_name) DO NOTHING;

COMMENT ON TABLE policy_rules IS 'Treasury fee policy rules and payout approval thresholds.';
COMMENT ON TABLE approval_requests IS 'Multi-signature approval workflows for high-value treasury operations.';
COMMENT ON TABLE approval_signatures IS 'Individual administrator signatures attached to an approval request.';