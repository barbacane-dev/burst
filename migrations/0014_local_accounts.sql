-- Local accounts (ADR-015): the keys Burst signs its own access tokens with,
-- and the sessions its refresh tokens belong to.

-- The newest key not retired signs; every key not retired verifies.
CREATE TABLE signing_keys (
    id          UUID PRIMARY KEY,
    algorithm   TEXT NOT NULL CHECK (algorithm = 'ES256'),
    -- PKCS #8 DER.
    private_key BYTEA NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    retired_at  TIMESTAMPTZ
);

-- One row per sign-in. Each refresh replaces token_hash and keeps the hash it
-- replaced, so a refresh token presented after its rotation is recognised as
-- reused and ends the session.
CREATE TABLE sessions (
    id                  UUID PRIMARY KEY,
    user_id             UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash          BYTEA NOT NULL UNIQUE,
    previous_token_hash BYTEA UNIQUE,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    refreshed_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at          TIMESTAMPTZ NOT NULL,
    revoked_at          TIMESTAMPTZ
);

CREATE INDEX idx_sessions_user ON sessions(user_id);
