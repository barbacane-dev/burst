-- The open WebSocket connections of every node, which say who is online
-- (ADR-004). A connection refreshes its row while open and deletes it on
-- close; the row of a node that stopped expires, and a sweep removes it.
-- Unlogged: the rows are refreshed every 30 seconds, need no WAL, and are
-- rebuilt by the sockets after a database crash empties the table.
CREATE UNLOGGED TABLE ws_connections (
    connection_id UUID PRIMARY KEY,
    user_id       UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    seen_until    TIMESTAMPTZ NOT NULL
);

CREATE INDEX idx_ws_connections_user ON ws_connections(user_id, seen_until);
