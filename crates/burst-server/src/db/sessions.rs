//! Local sign-in sessions and their rotating refresh tokens (ADR-015).

use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct SessionRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub token_hash: Vec<u8>,
    pub previous_token_hash: Option<Vec<u8>>,
    /// What the last refresh derived `token_hash`'s token with.
    pub rotation_salt: Option<Vec<u8>>,
    pub refreshed_at: jiff_sqlx::Timestamp,
    pub expires_at: jiff_sqlx::Timestamp,
    pub revoked_at: Option<jiff_sqlx::Timestamp>,
}

const COLUMNS: &str = "id, user_id, token_hash, previous_token_hash, rotation_salt, refreshed_at, \
                       expires_at, revoked_at";

pub async fn create(
    pool: &PgPool,
    id: Uuid,
    user_id: Uuid,
    token_hash: &[u8],
    expires_at: Timestamp,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO sessions (id, user_id, token_hash, expires_at) VALUES ($1, $2, $3, $4)",
    )
    .bind(id)
    .bind(user_id)
    .bind(token_hash)
    .bind(expires_at.to_sqlx())
    .execute(pool)
    .await?;
    Ok(())
}

/// The session a refresh token belongs to, now or before its last rotation,
/// locked for the rest of `tx`.
pub async fn find_for_update(
    tx: &mut sqlx::PgConnection,
    token_hash: &[u8],
) -> Result<Option<SessionRow>, sqlx::Error> {
    sqlx::query_as::<_, SessionRow>(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM sessions \
         WHERE token_hash = $1 OR previous_token_hash = $1 FOR UPDATE"
    )))
    .bind(token_hash)
    .fetch_optional(tx)
    .await
}

/// Replaces the session's refresh token, keeping the one it replaces and the
/// salt the new one was derived with.
pub async fn rotate(
    tx: &mut sqlx::PgConnection,
    id: Uuid,
    token_hash: &[u8],
    rotation_salt: &[u8],
    expires_at: Timestamp,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE sessions SET previous_token_hash = token_hash, token_hash = $2, \
         rotation_salt = $3, refreshed_at = now(), expires_at = $4 WHERE id = $1",
    )
    .bind(id)
    .bind(token_hash)
    .bind(rotation_salt)
    .bind(expires_at.to_sqlx())
    .execute(tx)
    .await?;
    Ok(())
}

pub async fn revoke(executor: impl sqlx::PgExecutor<'_>, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE sessions SET revoked_at = now() WHERE id = $1 AND revoked_at IS NULL")
        .bind(id)
        .execute(executor)
        .await?;
    Ok(())
}

/// Ends every session of the user.
pub async fn revoke_all(
    executor: impl sqlx::PgExecutor<'_>,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE sessions SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL")
        .bind(user_id)
        .execute(executor)
        .await?;
    Ok(())
}

/// Ends every session of the user but `keep`.
pub async fn revoke_all_but(
    executor: impl sqlx::PgExecutor<'_>,
    user_id: Uuid,
    keep: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE sessions SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL \
         AND id IS DISTINCT FROM $2",
    )
    .bind(user_id)
    .bind(keep)
    .execute(executor)
    .await?;
    Ok(())
}

/// Whether the user's session is neither revoked nor expired.
pub async fn is_live(pool: &PgPool, id: Uuid, user_id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sessions \
         WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL AND expires_at > now())",
    )
    .bind(id)
    .bind(user_id)
    .fetch_one(pool)
    .await
}

/// Removes the user's sessions that ended at least `keep` ago.
pub async fn prune(
    pool: &PgPool,
    user_id: Uuid,
    keep: jiff::SignedDuration,
) -> Result<(), sqlx::Error> {
    let cutoff = Timestamp::now() - keep;
    sqlx::query(
        "DELETE FROM sessions WHERE user_id = $1 \
         AND (expires_at < $2 OR revoked_at < $2)",
    )
    .bind(user_id)
    .bind(cutoff.to_sqlx())
    .execute(pool)
    .await?;
    Ok(())
}
