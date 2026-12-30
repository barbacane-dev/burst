//! The clients members are using, which hold their pushes back (ADR-019).

use sqlx::PgPool;
use uuid::Uuid;

/// How long a report of activity holds. Clients repeat it every 30 seconds,
/// so a client that stops reporting, as a phone that sleeps does, is
/// inactive within this.
pub const ACTIVE_FOR_SECS: i64 = 75;

/// Records the socket's client as active for `ACTIVE_FOR_SECS` from now.
pub async fn mark_active(
    pool: &PgPool,
    connection_id: Uuid,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO client_activity (connection_id, user_id, active_until) \
         VALUES ($1, $2, now() + interval '{ACTIVE_FOR_SECS} seconds') \
         ON CONFLICT (connection_id) DO UPDATE SET active_until = EXCLUDED.active_until"
    )))
    .bind(connection_id)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Records that the socket's client is no longer active, or is gone.
pub async fn mark_inactive(pool: &PgPool, connection_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM client_activity WHERE connection_id = $1")
        .bind(connection_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Those of `user_ids` with a client active now.
pub async fn active_among(pool: &PgPool, user_ids: &[Uuid]) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT DISTINCT user_id FROM client_activity \
         WHERE user_id = ANY($1) AND active_until > now()",
    )
    .bind(user_ids)
    .fetch_all(pool)
    .await
}

/// Deletes the reports that expired, left by sockets of a node that stopped
/// without closing them. Returns how many.
pub async fn delete_expired(pool: &PgPool) -> Result<u64, sqlx::Error> {
    let result = sqlx::query("DELETE FROM client_activity WHERE active_until <= now()")
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}
