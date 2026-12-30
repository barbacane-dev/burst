-- The random salt the last refresh derived the session's refresh token with,
-- from the token it replaced. Presented again within a minute of that
-- refresh, the replaced token gets the same refresh token back (ADR-015).
ALTER TABLE sessions ADD COLUMN rotation_salt BYTEA;
