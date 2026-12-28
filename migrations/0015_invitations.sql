-- Invitations to create a Burst account (ADR-015). The token is shown once,
-- at creation, and stored as its SHA-256; an invitation is used once and
-- lasts 24 hours.
CREATE TABLE invitations (
    id          UUID PRIMARY KEY,
    token_hash  BYTEA NOT NULL UNIQUE,
    role        TEXT NOT NULL CHECK (role IN ('integrator', 'moderator', 'member', 'guest')),
    note        TEXT,
    created_by  UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at  TIMESTAMPTZ NOT NULL,
    accepted_at TIMESTAMPTZ,
    accepted_by UUID REFERENCES users(id) ON DELETE SET NULL,
    revoked_at  TIMESTAMPTZ
);

CREATE INDEX idx_invitations_expires ON invitations(expires_at);
