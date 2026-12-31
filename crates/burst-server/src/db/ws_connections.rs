//! The open WebSocket connections of every node: who is online (ADR-004).

use sqlx::PgPool;
use uuid::Uuid;

/// How long a connection counts without a refresh. Open sockets refresh every
/// [`REFRESH_SECS`], so the connections of a node that stopped expire within
/// this.
pub const SEEN_FOR_SECS: i64 = 90;
/// How often an open socket refreshes its row.
pub const REFRESH_SECS: u64 = 30;

/// Records a new connection. Returns whether the user had no other live
/// connection, on any node: they just came online.
pub async fn connect(
    pool: &PgPool,
    connection_id: Uuid,
    user_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "WITH before AS ( \
           SELECT EXISTS (SELECT 1 FROM ws_connections WHERE user_id = $2 AND seen_until > now()) AS online \
         ), added AS ( \
           INSERT INTO ws_connections (connection_id, user_id, seen_until) \
           VALUES ($1, $2, now() + interval '{SEEN_FOR_SECS} seconds') \
           ON CONFLICT (connection_id) DO UPDATE SET seen_until = EXCLUDED.seen_until \
         ) \
         SELECT NOT online FROM before"
    )))
    .bind(connection_id)
    .bind(user_id)
    .fetch_one(pool)
    .await
}

/// Keeps an open connection counted for another [`SEEN_FOR_SECS`].
pub async fn refresh(pool: &PgPool, connection_id: Uuid, user_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO ws_connections (connection_id, user_id, seen_until) \
         VALUES ($1, $2, now() + interval '{SEEN_FOR_SECS} seconds') \
         ON CONFLICT (connection_id) DO UPDATE SET seen_until = EXCLUDED.seen_until"
    )))
    .bind(connection_id)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Removes a closed connection. Returns whether the user has no live
/// connection left, on any node: they just went offline.
pub async fn disconnect(
    pool: &PgPool,
    connection_id: Uuid,
    user_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "WITH gone AS (DELETE FROM ws_connections WHERE connection_id = $1) \
         SELECT NOT EXISTS ( \
           SELECT 1 FROM ws_connections \
           WHERE user_id = $2 AND connection_id <> $1 AND seen_until > now() \
         )",
    )
    .bind(connection_id)
    .bind(user_id)
    .fetch_one(pool)
    .await
}

/// Those of `user_ids` with a live connection on any node.
pub async fn online_among(pool: &PgPool, user_ids: &[Uuid]) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT DISTINCT user_id FROM ws_connections \
         WHERE user_id = ANY($1) AND seen_until > now()",
    )
    .bind(user_ids)
    .fetch_all(pool)
    .await
}

/// How many users have a live connection, across the deployment.
pub async fn online_count(pool: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(DISTINCT user_id) FROM ws_connections WHERE seen_until > now()",
    )
    .fetch_one(pool)
    .await
}

/// Deletes the expired connections, left by a node that stopped without
/// closing them. Returns the users they belonged to who have no live
/// connection left: they went offline.
pub async fn sweep(pool: &PgPool) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "WITH gone AS (DELETE FROM ws_connections WHERE seen_until <= now() RETURNING user_id) \
         SELECT DISTINCT g.user_id FROM gone g \
         WHERE NOT EXISTS ( \
           SELECT 1 FROM ws_connections c WHERE c.user_id = g.user_id AND c.seen_until > now() \
         )",
    )
    .fetch_all(pool)
    .await
}
