-- Web push (ADR-019).

-- The key Burst signs its pushes with (RFC 8292): one for the instance, kept
-- so every node signs alike and subscriptions outlive restarts.
CREATE TABLE vapid_keys (
    id          UUID PRIMARY KEY,
    -- PKCS #8 DER of a P-256 key.
    private_key BYTEA NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- A browser's subscription to a member's notifications (RFC 8030, RFC 8291).
CREATE TABLE push_subscriptions (
    id         UUID PRIMARY KEY,
    user_id    UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    -- The Burst session it was made with: no push once that session ends.
    session_id UUID REFERENCES sessions(id) ON DELETE CASCADE,
    endpoint   TEXT NOT NULL UNIQUE,
    -- The browser's P-256 public key, uncompressed, and its auth secret.
    p256dh     BYTEA NOT NULL CHECK (octet_length(p256dh) = 65),
    auth       BYTEA NOT NULL CHECK (octet_length(auth) = 16),
    -- The instance's address the browser subscribed from.
    origin     TEXT NOT NULL,
    -- What the member sees in their device list.
    device     TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_push_subscriptions_user ON push_subscriptions(user_id);

-- Clients in use, one row per socket: a member with a row not yet expired
-- gets no push.
CREATE TABLE client_activity (
    connection_id UUID PRIMARY KEY,
    user_id       UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    active_until  TIMESTAMPTZ NOT NULL
);

CREATE INDEX idx_client_activity_user ON client_activity(user_id);
