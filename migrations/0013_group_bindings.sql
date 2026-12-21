-- Group bindings: channel membership granted from the identity provider's
-- groups (ADR-017). A binding names a channel, a group and the role its
-- members get; Burst applies it at sign-in and whenever the binding changes.
CREATE TABLE channel_group_bindings (
    id          UUID PRIMARY KEY,
    channel_id  UUID NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    group_name  TEXT NOT NULL,
    role        TEXT NOT NULL CHECK (role IN ('member', 'moderator')),
    created_by  UUID NOT NULL REFERENCES users(id),
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (channel_id, group_name)
);

CREATE INDEX idx_channel_group_bindings_group ON channel_group_bindings(group_name);

-- The groups each user's identity carried at their last sign-in, so a binding
-- applies to existing users the moment it is created.
CREATE TABLE user_groups (
    user_id    UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    groups     TEXT[] NOT NULL,
    synced_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_user_groups_groups ON user_groups USING GIN (groups);

-- The binding a membership was granted by; NULL for a membership added by hand.
ALTER TABLE channel_members
    ADD COLUMN binding_id UUID REFERENCES channel_group_bindings(id) ON DELETE SET NULL;
