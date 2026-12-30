//! Browsers subscribed to a member's notifications (ADR-019).

use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct SubscriptionRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub endpoint: String,
    pub p256dh: Vec<u8>,
    pub auth: Vec<u8>,
    pub origin: String,
    pub device: String,
    pub created_at: jiff_sqlx::Timestamp,
}

const COLUMNS: &str =
    "s.id, s.user_id, s.endpoint, s.p256dh, s.auth, s.origin, s.device, s.created_at";

/// A subscription that still delivers: its member is active and the Burst
/// session it was made with, if any, has not ended.
const DELIVERS: &str = "u.deactivated_at IS NULL AND (s.session_id IS NULL OR EXISTS ( \
     SELECT 1 FROM sessions se WHERE se.id = s.session_id \
     AND se.revoked_at IS NULL AND se.expires_at > now()))";

pub struct NewSubscription<'a> {
    pub user_id: Uuid,
    pub session_id: Option<Uuid>,
    pub endpoint: &'a str,
    pub p256dh: &'a [u8],
    pub auth: &'a [u8],
    pub origin: &'a str,
    pub device: &'a str,
}

#[derive(Debug, FromRow)]
pub struct Upserted {
    #[sqlx(flatten)]
    pub row: SubscriptionRow,
    /// Whether the endpoint was new to its member.
    pub created: bool,
}

/// Stores the subscription. One endpoint is one browser: registered again by
/// the same member, it keeps its id and date; by another, it becomes theirs
/// under a new id.
pub async fn upsert(pool: &PgPool, new: NewSubscription<'_>) -> Result<Upserted, sqlx::Error> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO push_subscriptions AS s \
         (id, user_id, session_id, endpoint, p256dh, auth, origin, device) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         ON CONFLICT (endpoint) DO UPDATE SET \
         id = CASE WHEN s.user_id = EXCLUDED.user_id THEN s.id ELSE EXCLUDED.id END, \
         created_at = CASE WHEN s.user_id = EXCLUDED.user_id THEN s.created_at ELSE now() END, \
         user_id = EXCLUDED.user_id, session_id = EXCLUDED.session_id, \
         p256dh = EXCLUDED.p256dh, auth = EXCLUDED.auth, origin = EXCLUDED.origin, \
         device = EXCLUDED.device \
         RETURNING {COLUMNS}, s.id = $1 AS created"
    )))
    .bind(burst_core::id::new_id())
    .bind(new.user_id)
    .bind(new.session_id)
    .bind(new.endpoint)
    .bind(new.p256dh)
    .bind(new.auth)
    .bind(new.origin)
    .bind(new.device)
    .fetch_one(pool)
    .await
}

/// The member's subscriptions that still deliver, newest first.
pub async fn list_for_user(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Vec<SubscriptionRow>, sqlx::Error> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM push_subscriptions s JOIN users u ON u.id = s.user_id \
         WHERE s.user_id = $1 AND {DELIVERS} ORDER BY s.created_at DESC, s.id DESC"
    )))
    .bind(user_id)
    .fetch_all(pool)
    .await
}

/// The subscriptions that deliver to any of `user_ids`.
pub async fn list_delivering(
    pool: &PgPool,
    user_ids: &[Uuid],
) -> Result<Vec<SubscriptionRow>, sqlx::Error> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM push_subscriptions s JOIN users u ON u.id = s.user_id \
         WHERE s.user_id = ANY($1) AND {DELIVERS}"
    )))
    .bind(user_ids)
    .fetch_all(pool)
    .await
}

/// Deletes the member's subscription; false when they have none with that id.
pub async fn delete_for_user(pool: &PgPool, user_id: Uuid, id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM push_subscriptions WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Deletes a subscription its push service no longer knows.
pub async fn delete(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM push_subscriptions WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Deletes the subscriptions whose Burst session has ended. Returns how many.
pub async fn delete_ended(pool: &PgPool) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "DELETE FROM push_subscriptions s USING sessions se WHERE se.id = s.session_id \
         AND (se.revoked_at IS NOT NULL OR se.expires_at <= now())",
    )
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}
