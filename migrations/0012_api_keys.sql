-- API keys: credentials Burst issues to bot accounts, so bots and declarative
-- clients authenticate without the gateway (ADR-017). Only a hash of each key
-- is kept; the key itself is shown once, when it is issued.
CREATE TABLE api_keys (
    id           UUID PRIMARY KEY,
    user_id      UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name         TEXT NOT NULL,
    prefix       TEXT NOT NULL,
    secret_hash  BYTEA NOT NULL UNIQUE,
    created_by   UUID NOT NULL REFERENCES users(id),
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at   TIMESTAMPTZ,
    last_used_at TIMESTAMPTZ,
    revoked_at   TIMESTAMPTZ
);

CREATE INDEX idx_api_keys_user ON api_keys(user_id);

-- The key an action was taken with, when it was taken with one.
ALTER TABLE audit_log ADD COLUMN api_key_id UUID REFERENCES api_keys(id) ON DELETE SET NULL;
