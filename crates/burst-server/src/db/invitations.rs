//! Invitations to create a Burst account (ADR-015).

use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct InvitationRow {
    pub id: Uuid,
    pub role: String,
    pub note: Option<String>,
    pub created_by: Option<Uuid>,
    pub created_at: jiff_sqlx::Timestamp,
    pub expires_at: jiff_sqlx::Timestamp,
}

const COLUMNS: &str = "id, role, note, created_by, created_at, expires_at";

/// How long an invitation's row is kept after it can no longer be used.
const KEEP_DAYS: i64 = 30;

pub struct NewInvitation<'a> {
    pub id: Uuid,
    pub token_hash: &'a [u8],
    pub role: &'a str,
    pub note: Option<&'a str>,
    pub created_by: Uuid,
    pub expires_at: Timestamp,
}

/// Stores the invitation, and removes those that ended long ago.
pub async fn create(pool: &PgPool, new: NewInvitation<'_>) -> Result<InvitationRow, sqlx::Error> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DELETE FROM invitations WHERE expires_at < now() - interval '{KEEP_DAYS} days'"
    )))
    .execute(pool)
    .await?;
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO invitations (id, token_hash, role, note, created_by, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING {COLUMNS}"
    )))
    .bind(new.id)
    .bind(new.token_hash)
    .bind(new.role)
    .bind(new.note)
    .bind(new.created_by)
    .bind(new.expires_at.to_sqlx())
    .fetch_one(pool)
    .await
}

/// The invitations that can still be used, newest first.
pub async fn list_pending(pool: &PgPool) -> Result<Vec<InvitationRow>, sqlx::Error> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM invitations \
         WHERE accepted_at IS NULL AND revoked_at IS NULL AND expires_at > now() \
         ORDER BY created_at DESC"
    )))
    .fetch_all(pool)
    .await
}

/// Revokes an invitation that can still be used. `false` when there is none.
pub async fn revoke(pool: &PgPool, id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE invitations SET revoked_at = now() \
         WHERE id = $1 AND accepted_at IS NULL AND revoked_at IS NULL AND expires_at > now()",
    )
    .bind(id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// The invitation a token names, if it can still be used.
pub async fn find_valid(
    pool: &PgPool,
    token_hash: &[u8],
) -> Result<Option<InvitationRow>, sqlx::Error> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM invitations WHERE token_hash = $1 \
         AND accepted_at IS NULL AND revoked_at IS NULL AND expires_at > now()"
    )))
    .bind(token_hash)
    .fetch_optional(pool)
    .await
}

/// As `find_valid`, locked for the rest of `tx`, so one acceptance uses it.
pub async fn find_valid_for_update(
    tx: &mut Transaction<'_, Postgres>,
    token_hash: &[u8],
) -> Result<Option<InvitationRow>, sqlx::Error> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM invitations WHERE token_hash = $1 \
         AND accepted_at IS NULL AND revoked_at IS NULL AND expires_at > now() FOR UPDATE"
    )))
    .bind(token_hash)
    .fetch_optional(&mut **tx)
    .await
}

pub async fn mark_accepted(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE invitations SET accepted_at = now(), accepted_by = $2 WHERE id = $1")
        .bind(id)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
