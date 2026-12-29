use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct ApiKeyRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub prefix: String,
    pub created_by: Uuid,
    pub created_at: jiff_sqlx::Timestamp,
    pub expires_at: Option<jiff_sqlx::Timestamp>,
    pub last_used_at: Option<jiff_sqlx::Timestamp>,
    pub revoked_at: Option<jiff_sqlx::Timestamp>,
}

const COLUMNS: &str =
    "id, user_id, name, prefix, created_by, created_at, expires_at, last_used_at, revoked_at";

pub struct NewApiKey<'a> {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: &'a str,
    pub prefix: &'a str,
    pub secret_hash: &'a [u8],
    pub created_by: Uuid,
    pub expires_at: Option<Timestamp>,
}

pub async fn create(pool: &PgPool, key: &NewApiKey<'_>) -> Result<ApiKeyRow, sqlx::Error> {
    sqlx::query_as::<_, ApiKeyRow>(sqlx::AssertSqlSafe(format!(
        "INSERT INTO api_keys (id, user_id, name, prefix, secret_hash, created_by, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING {COLUMNS}"
    )))
    .bind(key.id)
    .bind(key.user_id)
    .bind(key.name)
    .bind(key.prefix)
    .bind(key.secret_hash)
    .bind(key.created_by)
    .bind(key.expires_at.map(ToSqlx::to_sqlx))
    .fetch_one(pool)
    .await
}

/// The keys of `user_id` that have not been revoked, newest first.
pub async fn list_for_user(pool: &PgPool, user_id: Uuid) -> Result<Vec<ApiKeyRow>, sqlx::Error> {
    sqlx::query_as::<_, ApiKeyRow>(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM api_keys \
         WHERE user_id = $1 AND revoked_at IS NULL ORDER BY id DESC"
    )))
    .bind(user_id)
    .fetch_all(pool)
    .await
}

/// Key `id` of `user_id`, unless it has been revoked.
pub async fn find_for_user(
    pool: &PgPool,
    user_id: Uuid,
    id: Uuid,
) -> Result<Option<ApiKeyRow>, sqlx::Error> {
    sqlx::query_as::<_, ApiKeyRow>(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM api_keys \
         WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL"
    )))
    .bind(id)
    .bind(user_id)
    .fetch_optional(pool)
    .await
}

/// Revokes key `id` of `user_id`. Returns whether a live key was revoked.
pub async fn revoke(pool: &PgPool, user_id: Uuid, id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE api_keys SET revoked_at = now() \
         WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL",
    )
    .bind(id)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// The live key whose secret hashes to `secret_hash`: not revoked, not expired.
pub async fn find_live_by_hash(
    pool: &PgPool,
    secret_hash: &[u8],
) -> Result<Option<ApiKeyRow>, sqlx::Error> {
    sqlx::query_as::<_, ApiKeyRow>(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM api_keys \
         WHERE secret_hash = $1 AND revoked_at IS NULL \
           AND (expires_at IS NULL OR expires_at > now())"
    )))
    .bind(secret_hash)
    .fetch_optional(pool)
    .await
}

/// Whether key `id` is live: not revoked, not expired.
pub async fn is_live(pool: &PgPool, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM api_keys \
         WHERE id = $1 AND revoked_at IS NULL \
           AND (expires_at IS NULL OR expires_at > now()))",
    )
    .bind(id)
    .fetch_one(pool)
    .await
}

/// Records that key `id` was used, at most once a minute so authentication
/// does not write on every request.
pub async fn touch(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE api_keys SET last_used_at = now() \
         WHERE id = $1 AND (last_used_at IS NULL OR last_used_at < now() - interval '1 minute')",
    )
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}
