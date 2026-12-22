use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct GroupBindingRow {
    pub id: Uuid,
    pub channel_id: Uuid,
    pub group_name: String,
    pub role: String,
    pub created_by: Uuid,
    pub created_at: jiff_sqlx::Timestamp,
}

const COLUMNS: &str = "id, channel_id, group_name, role, created_by, created_at";

pub async fn create(
    pool: &PgPool,
    id: Uuid,
    channel_id: Uuid,
    group_name: &str,
    role: &str,
    created_by: Uuid,
) -> Result<GroupBindingRow, sqlx::Error> {
    sqlx::query_as::<_, GroupBindingRow>(sqlx::AssertSqlSafe(format!(
        "INSERT INTO channel_group_bindings (id, channel_id, group_name, role, created_by) \
         VALUES ($1, $2, $3, $4, $5) RETURNING {COLUMNS}"
    )))
    .bind(id)
    .bind(channel_id)
    .bind(group_name)
    .bind(role)
    .bind(created_by)
    .fetch_one(pool)
    .await
}

pub async fn list_for_channel(
    pool: &PgPool,
    channel_id: Uuid,
) -> Result<Vec<GroupBindingRow>, sqlx::Error> {
    sqlx::query_as::<_, GroupBindingRow>(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM channel_group_bindings WHERE channel_id = $1 ORDER BY group_name"
    )))
    .bind(channel_id)
    .fetch_all(pool)
    .await
}

pub async fn find(
    pool: &PgPool,
    channel_id: Uuid,
    id: Uuid,
) -> Result<Option<GroupBindingRow>, sqlx::Error> {
    sqlx::query_as::<_, GroupBindingRow>(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM channel_group_bindings WHERE id = $1 AND channel_id = $2"
    )))
    .bind(id)
    .bind(channel_id)
    .fetch_optional(pool)
    .await
}

pub async fn find_by_group(
    pool: &PgPool,
    channel_id: Uuid,
    group_name: &str,
) -> Result<Option<GroupBindingRow>, sqlx::Error> {
    sqlx::query_as::<_, GroupBindingRow>(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM channel_group_bindings WHERE channel_id = $1 AND group_name = $2"
    )))
    .bind(channel_id)
    .bind(group_name)
    .fetch_optional(pool)
    .await
}

pub async fn update_role(
    pool: &PgPool,
    id: Uuid,
    role: &str,
) -> Result<Option<GroupBindingRow>, sqlx::Error> {
    sqlx::query_as::<_, GroupBindingRow>(sqlx::AssertSqlSafe(format!(
        "UPDATE channel_group_bindings SET role = $2 WHERE id = $1 RETURNING {COLUMNS}"
    )))
    .bind(id)
    .bind(role)
    .fetch_optional(pool)
    .await
}

pub async fn delete(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM channel_group_bindings WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Every binding of any of `groups`.
pub async fn for_groups(
    pool: &PgPool,
    groups: &[String],
) -> Result<Vec<GroupBindingRow>, sqlx::Error> {
    sqlx::query_as::<_, GroupBindingRow>(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM channel_group_bindings WHERE group_name = ANY($1) ORDER BY id"
    )))
    .bind(groups)
    .fetch_all(pool)
    .await
}

/// The groups `user_id` carried at their last sign-in, if Burst has seen any.
pub async fn user_groups(pool: &PgPool, user_id: Uuid) -> Result<Option<Vec<String>>, sqlx::Error> {
    sqlx::query_scalar::<_, Vec<String>>("SELECT groups FROM user_groups WHERE user_id = $1")
        .bind(user_id)
        .fetch_optional(pool)
        .await
}

pub async fn set_user_groups(
    pool: &PgPool,
    user_id: Uuid,
    groups: &[String],
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO user_groups (user_id, groups) VALUES ($1, $2) \
         ON CONFLICT (user_id) DO UPDATE SET groups = EXCLUDED.groups, synced_at = now()",
    )
    .bind(user_id)
    .bind(groups)
    .execute(pool)
    .await?;
    Ok(())
}

/// Active users whose last known groups include `group_name`.
pub async fn users_in_group(pool: &PgPool, group_name: &str) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar::<_, Uuid>(
        "SELECT g.user_id FROM user_groups g JOIN users u ON u.id = g.user_id \
         WHERE $1 = ANY(g.groups) AND u.deactivated_at IS NULL",
    )
    .bind(group_name)
    .fetch_all(pool)
    .await
}

/// Users holding a membership `binding_id` granted.
pub async fn users_granted_by(pool: &PgPool, binding_id: Uuid) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar::<_, Uuid>("SELECT user_id FROM channel_members WHERE binding_id = $1")
        .bind(binding_id)
        .fetch_all(pool)
        .await
}

/// A membership of `user_id`: the channel, its role, and the binding that
/// granted it, if one did.
#[derive(Debug, Clone, FromRow)]
pub struct MembershipRow {
    pub channel_id: Uuid,
    pub role: String,
    pub binding_id: Option<Uuid>,
}

pub async fn memberships(pool: &PgPool, user_id: Uuid) -> Result<Vec<MembershipRow>, sqlx::Error> {
    sqlx::query_as::<_, MembershipRow>(
        "SELECT channel_id, role, binding_id FROM channel_members WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
}

/// Adds a membership a binding grants. A membership that appeared meanwhile is
/// left as it is.
pub async fn grant(
    pool: &PgPool,
    channel_id: Uuid,
    user_id: Uuid,
    role: &str,
    binding_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "INSERT INTO channel_members (channel_id, user_id, role, binding_id) \
         VALUES ($1, $2, $3, $4) ON CONFLICT (channel_id, user_id) DO NOTHING",
    )
    .bind(channel_id)
    .bind(user_id)
    .bind(role)
    .bind(binding_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Moves a bound membership to another binding or role. A membership added by
/// hand is never touched.
pub async fn regrant(
    pool: &PgPool,
    channel_id: Uuid,
    user_id: Uuid,
    role: &str,
    binding_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE channel_members SET role = $3, binding_id = $4 \
         WHERE channel_id = $1 AND user_id = $2 AND binding_id IS NOT NULL",
    )
    .bind(channel_id)
    .bind(user_id)
    .bind(role)
    .bind(binding_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Removes a bound membership. A membership added by hand is never touched.
pub async fn revoke(pool: &PgPool, channel_id: Uuid, user_id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "DELETE FROM channel_members \
         WHERE channel_id = $1 AND user_id = $2 AND binding_id IS NOT NULL",
    )
    .bind(channel_id)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}
