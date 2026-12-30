use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{delete, get, put};
use axum::{Json, Router};
use burst_core::time::rfc3339;
use bytes::Bytes;
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::api::PaginatedResponse;
use crate::api::channels::{
    ChannelMemberResponse, ChannelResponse, CreateChannelRequest, announce_left,
    channel_to_response, create_named_channel, member_to_response,
};
use crate::api::extractors::{
    AdminUser, AuthUser, IntegrationUser, PaginationParams, QueryTokenAuthUser,
};
use crate::db;
use crate::error::ApiError;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/admin/users", get(list_users).post(create_user))
        .route("/admin/users/{user_id}", get(get_user).patch(update_user))
        .route("/admin/users/{user_id}/password", put(reset_password))
        .route(
            "/admin/invitations",
            get(list_invitations).post(create_invitation),
        )
        .route(
            "/admin/invitations/{invitation_id}",
            delete(revoke_invitation),
        )
        .route("/admin/channels", get(list_channels).post(create_channel))
        .route(
            "/admin/channels/{channel_id}",
            get(get_channel)
                .patch(update_channel)
                .delete(delete_channel),
        )
        .route(
            "/admin/channels/{channel_id}/members",
            get(list_channel_members).post(add_channel_member),
        )
        .route(
            "/admin/channels/{channel_id}/group-bindings",
            get(list_group_bindings).post(create_group_binding),
        )
        .route(
            "/admin/channels/{channel_id}/group-bindings/{binding_id}",
            get(get_group_binding)
                .patch(update_group_binding)
                .delete(delete_group_binding),
        )
        .route(
            "/admin/channels/{channel_id}/members/{user_id}",
            get(get_channel_member)
                .patch(update_channel_member)
                .delete(remove_channel_member),
        )
        .route("/admin/audit-log", get(list_audit_log))
        .route("/admin/emojis", get(list_emojis_admin).post(create_emoji))
        .route(
            "/admin/emojis/{emoji_id}",
            get(get_emoji).delete(delete_emoji),
        )
        .route("/emojis", get(list_emojis))
        .route("/emojis/{emoji_id}/image", get(emoji_image))
        .route("/admin/bots", get(list_bots).post(create_bot))
        .route(
            "/admin/bots/{bot_id}",
            get(get_bot).patch(update_bot).delete(delete_bot),
        )
        .route(
            "/admin/bots/{bot_id}/keys",
            get(list_bot_keys).post(create_bot_key),
        )
        .route(
            "/admin/bots/{bot_id}/keys/{key_id}",
            get(get_bot_key).delete(revoke_bot_key),
        )
        .route("/admin/exports", get(list_exports).post(create_export))
        .route(
            "/admin/exports/{export_id}",
            get(get_export).delete(delete_export),
        )
        .route("/admin/exports/{export_id}/download", get(download_export))
}

// ── Response types ──

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdminUserResponse {
    id: String,
    username: String,
    display_name: String,
    email: Option<String>,
    role: String,
    is_bot: bool,
    deactivated_at: Option<String>,
    created_at: String,
}

fn user_to_response(row: &db::users::UserRow) -> AdminUserResponse {
    AdminUserResponse {
        id: burst_core::id::format_user_id(row.id),
        username: row.username.clone(),
        display_name: row.display_name.clone(),
        email: row.email.clone(),
        role: row.role.clone(),
        is_bot: row.is_bot,
        deactivated_at: row.deactivated_at.map(rfc3339),
        created_at: rfc3339(row.created_at),
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AuditLogResponse {
    id: String,
    user_id: Option<String>,
    action: String,
    target_type: String,
    target_id: String,
    metadata: Option<serde_json::Value>,
    created_at: String,
    /// The API key the action was taken with, if any.
    api_key_id: Option<String>,
}

// ── User management ──

async fn list_users(
    _admin: AdminUser,
    State(state): State<AppState>,
    Query(params): Query<PaginationParams>,
) -> Result<Json<PaginatedResponse<AdminUserResponse>>, ApiError> {
    let limit = params.clamped_limit();
    let users = db::users::list_all(&state.db, params.cursor_uuid(), limit + 1).await?;
    let has_more = users.len() as i64 > limit;
    let items: Vec<_> = users
        .iter()
        .take(limit as usize)
        .map(user_to_response)
        .collect();
    let cursor = if has_more {
        items.last().map(|u| u.id.clone())
    } else {
        None
    };
    Ok(Json(PaginatedResponse { items, cursor }))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdminUpdateUserRequest {
    role: Option<String>,
    deactivated: Option<bool>,
}

fn parse_user_id(user_id: &str) -> Result<uuid::Uuid, ApiError> {
    burst_core::id::parse_prefixed_id(user_id, "usr_")
        .or_else(|| uuid::Uuid::parse_str(user_id).ok())
        .ok_or_else(|| ApiError::BadRequest("invalid user ID".into()))
}

fn parse_channel_id(channel_id: &str) -> Result<uuid::Uuid, ApiError> {
    burst_core::id::parse_prefixed_id(channel_id, "ch_")
        .or_else(|| uuid::Uuid::parse_str(channel_id).ok())
        .ok_or_else(|| ApiError::BadRequest("invalid channel ID".into()))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateUserRequest {
    username: String,
    password: String,
    #[serde(default = "default_role")]
    role: String,
    display_name: Option<String>,
    email: Option<String>,
}

fn default_role() -> String {
    "member".into()
}

/// Creates an account with a password, any role.
async fn create_user(
    admin: AdminUser,
    State(state): State<AppState>,
    Json(body): Json<CreateUserRequest>,
) -> Result<(axum::http::StatusCode, Json<AdminUserResponse>), ApiError> {
    let account = crate::services::local_accounts::NewAccount::new(
        &body.username,
        body.display_name.as_deref(),
        body.email.as_deref(),
        &body.password,
    )?;
    let user =
        crate::services::local_accounts::create_user(&state.db, account, &body.role, admin.actor())
            .await?;
    Ok((
        axum::http::StatusCode::CREATED,
        Json(user_to_response(&user)),
    ))
}

async fn get_user(
    _admin: AdminUser,
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> Result<Json<AdminUserResponse>, ApiError> {
    let user = db::users::find_by_id(&state.db, parse_user_id(&user_id)?)
        .await?
        .ok_or_else(|| ApiError::NotFound("User".into()))?;
    Ok(Json(user_to_response(&user)))
}

async fn update_user(
    admin: AdminUser,
    State(state): State<AppState>,
    Path(user_id): Path<String>,
    Json(body): Json<AdminUpdateUserRequest>,
) -> Result<Json<AdminUserResponse>, ApiError> {
    let uid = parse_user_id(&user_id)?;

    let mut user = db::users::find_by_id(&state.db, uid)
        .await?
        .ok_or_else(|| ApiError::NotFound("User".into()))?;

    if let Some(ref role) = body.role {
        if !matches!(
            role.as_str(),
            "admin" | "integrator" | "moderator" | "member" | "guest"
        ) {
            return Err(ApiError::BadRequest(
                "role must be admin, integrator, moderator, member, or guest".into(),
            ));
        }
        user = db::users::update_role(&state.db, uid, role)
            .await?
            .ok_or_else(|| ApiError::NotFound("User".into()))?;

        db::audit_log::insert(
            &state.db,
            burst_core::id::new_id(),
            admin.actor(),
            "user.role_changed",
            "user",
            uid,
            Some(serde_json::json!({ "newRole": role })),
        )
        .await?;
    }

    if let Some(deactivated) = body.deactivated {
        if deactivated {
            if let Some(u) = db::users::deactivate(&state.db, uid).await? {
                user = u;
                db::audit_log::insert(
                    &state.db,
                    burst_core::id::new_id(),
                    admin.actor(),
                    "user.deactivated",
                    "user",
                    uid,
                    None,
                )
                .await?;
            }
        } else if let Some(u) = db::users::reactivate(&state.db, uid).await? {
            user = u;
            db::audit_log::insert(
                &state.db,
                burst_core::id::new_id(),
                admin.actor(),
                "user.reactivated",
                "user",
                uid,
                None,
            )
            .await?;
        }
    }

    Ok(Json(user_to_response(&user)))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PasswordResetRequest {
    password: String,
}

/// Gives a person a new password and ends their sessions.
async fn reset_password(
    admin: AdminUser,
    State(state): State<AppState>,
    Path(user_id): Path<String>,
    Json(body): Json<PasswordResetRequest>,
) -> Result<axum::http::StatusCode, ApiError> {
    let user = db::users::find_by_id(&state.db, parse_user_id(&user_id)?)
        .await?
        .ok_or_else(|| ApiError::NotFound("User".into()))?;
    crate::services::local_accounts::reset_password(
        &state.db,
        &user,
        &body.password,
        admin.actor(),
    )
    .await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

// ── Invitations ──

/// An invitation to create an account, as the admins see it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvitationResponse {
    pub id: String,
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_by: Option<String>,
    pub created_at: String,
    pub expires_at: String,
}

/// A new invitation, with the token its link carries. The token is shown
/// only here.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedInvitationResponse {
    #[serde(flatten)]
    pub invitation: InvitationResponse,
    pub token: String,
}

fn invitation_response(row: db::invitations::InvitationRow) -> InvitationResponse {
    InvitationResponse {
        id: burst_core::id::format_invitation_id(row.id),
        role: row.role,
        note: row.note,
        created_by: row.created_by.map(burst_core::id::format_user_id),
        created_at: rfc3339(row.created_at),
        expires_at: rfc3339(row.expires_at),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateInvitationRequest {
    role: String,
    #[serde(default)]
    note: Option<String>,
}

/// The invitations that can still be used, newest first.
async fn list_invitations(
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Result<Json<PaginatedResponse<InvitationResponse>>, ApiError> {
    let items = db::invitations::list_pending(&state.db)
        .await?
        .into_iter()
        .map(invitation_response)
        .collect();
    Ok(Json(PaginatedResponse {
        items,
        cursor: None,
    }))
}

async fn create_invitation(
    admin: AdminUser,
    State(state): State<AppState>,
    Json(body): Json<CreateInvitationRequest>,
) -> Result<(axum::http::StatusCode, Json<CreatedInvitationResponse>), ApiError> {
    let created = crate::services::local_accounts::invite(
        &state.db,
        &body.role,
        body.note.as_deref(),
        admin.actor(),
    )
    .await?;
    Ok((
        axum::http::StatusCode::CREATED,
        Json(CreatedInvitationResponse {
            invitation: invitation_response(created.invitation),
            token: created.token,
        }),
    ))
}

async fn revoke_invitation(
    admin: AdminUser,
    State(state): State<AppState>,
    Path(invitation_id): Path<String>,
) -> Result<axum::http::StatusCode, ApiError> {
    let id = burst_core::id::parse_prefixed_id(&invitation_id, "inv_")
        .ok_or_else(|| ApiError::BadRequest("invalid invitation ID".into()))?;
    crate::services::local_accounts::revoke_invitation(&state.db, id, admin.actor()).await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

// ── Channel management ──

async fn list_channels(
    _admin: AdminUser,
    State(state): State<AppState>,
    Query(params): Query<PaginationParams>,
) -> Result<Json<PaginatedResponse<ChannelResponse>>, ApiError> {
    let limit = params.clamped_limit();
    let channels = db::users::list_all_channels(&state.db, params.cursor_uuid(), limit + 1).await?;
    let has_more = channels.len() as i64 > limit;
    let items: Vec<_> = channels
        .iter()
        .take(limit as usize)
        .map(channel_to_response)
        .collect();
    let cursor = if has_more {
        items.last().map(|c| c.id.clone())
    } else {
        None
    };
    Ok(Json(PaginatedResponse { items, cursor }))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdminUpdateChannelRequest {
    is_archived: Option<bool>,
    name: Option<String>,
    topic: Option<String>,
    description: Option<String>,
}

async fn update_channel(
    admin: AdminUser,
    State(state): State<AppState>,
    Path(channel_id): Path<String>,
    Json(body): Json<AdminUpdateChannelRequest>,
) -> Result<Json<ChannelResponse>, ApiError> {
    let ch_id = parse_channel_id(&channel_id)?;

    // Name, topic and description belong to public and private channels;
    // direct messages have none.
    if body.name.is_some() || body.topic.is_some() || body.description.is_some() {
        configurable_channel(&state, ch_id).await?;
        if body.name.as_deref().is_some_and(|n| n.trim().is_empty()) {
            return Err(ApiError::BadRequest("name cannot be empty".into()));
        }
        let changed: Vec<&str> = [
            ("name", body.name.is_some()),
            ("topic", body.topic.is_some()),
            ("description", body.description.is_some()),
        ]
        .into_iter()
        .filter_map(|(field, set)| set.then_some(field))
        .collect();
        db::channels::update(
            &state.db,
            ch_id,
            &db::channels::UpdateChannel {
                name: body.name,
                topic: body.topic,
                description: body.description,
            },
        )
        .await?
        .ok_or_else(|| ApiError::NotFound("Channel".into()))?;
        audit(
            &state,
            admin.actor(),
            "channel.updated",
            "channel",
            ch_id,
            serde_json::json!({ "fields": changed }),
        )
        .await?;
    }

    let channel = if let Some(archived) = body.is_archived {
        let ch = if archived {
            db::channels::archive(&state.db, ch_id).await?
        } else {
            db::channels::unarchive(&state.db, ch_id).await?
        };
        let ch = ch.ok_or_else(|| ApiError::NotFound("Channel".into()))?;

        let action = if archived {
            "channel.archived"
        } else {
            "channel.unarchived"
        };
        db::audit_log::insert(
            &state.db,
            burst_core::id::new_id(),
            admin.actor(),
            action,
            "channel",
            ch_id,
            None,
        )
        .await?;

        ch
    } else {
        db::channels::find_by_id(&state.db, ch_id)
            .await?
            .ok_or_else(|| ApiError::NotFound("Channel".into()))?
    };

    Ok(Json(channel_to_response(&channel)))
}

async fn delete_channel(
    admin: AdminUser,
    State(state): State<AppState>,
    Path(channel_id): Path<String>,
) -> Result<axum::http::StatusCode, ApiError> {
    let ch_id = parse_channel_id(&channel_id)?;

    db::channels::find_by_id(&state.db, ch_id)
        .await?
        .ok_or_else(|| ApiError::NotFound("Channel".into()))?;

    sqlx::query("DELETE FROM channels WHERE id = $1")
        .bind(ch_id)
        .execute(&state.db)
        .await?;

    db::audit_log::insert(
        &state.db,
        burst_core::id::new_id(),
        admin.actor(),
        "channel.deleted",
        "channel",
        ch_id,
        None,
    )
    .await?;

    Ok(axum::http::StatusCode::NO_CONTENT)
}

// ── Channel configuration ──
//
// What a declarative client manages (ADR-017): any public or private channel's
// metadata, members and roles, without the admin being a member. Never
// messages, and never direct messages.

/// The public or private channel `id`. Direct messages are not workspace
/// configuration, so they are not found here.
async fn configurable_channel(
    state: &AppState,
    id: uuid::Uuid,
) -> Result<db::channels::ChannelRow, ApiError> {
    db::channels::find_by_id(&state.db, id)
        .await?
        .filter(|c| matches!(c.kind.as_str(), "public" | "private"))
        .ok_or_else(|| ApiError::NotFound("Channel".into()))
}

async fn audit(
    state: &AppState,
    actor: db::audit_log::Actor,
    action: &str,
    target_type: &str,
    target: uuid::Uuid,
    metadata: serde_json::Value,
) -> Result<(), ApiError> {
    db::audit_log::insert(
        &state.db,
        burst_core::id::new_id(),
        actor,
        action,
        target_type,
        target,
        Some(metadata),
    )
    .await?;
    Ok(())
}

async fn get_channel(
    _admin: AdminUser,
    State(state): State<AppState>,
    Path(channel_id): Path<String>,
) -> Result<Json<ChannelResponse>, ApiError> {
    let channel = configurable_channel(&state, parse_channel_id(&channel_id)?).await?;
    Ok(Json(channel_to_response(&channel)))
}

/// Creates a channel without making the admin a member, so the key a
/// declarative client uses never joins the channels it manages.
async fn create_channel(
    admin: AdminUser,
    State(state): State<AppState>,
    Json(body): Json<CreateChannelRequest>,
) -> Result<(axum::http::StatusCode, Json<ChannelResponse>), ApiError> {
    let channel = create_named_channel(&state, admin.user_id, body).await?;
    audit(
        &state,
        admin.actor(),
        "channel.created",
        "channel",
        channel.id,
        serde_json::json!({ "slug": channel.slug }),
    )
    .await?;
    Ok((
        axum::http::StatusCode::CREATED,
        Json(channel_to_response(&channel)),
    ))
}

async fn list_channel_members(
    _admin: AdminUser,
    State(state): State<AppState>,
    Path(channel_id): Path<String>,
) -> Result<Json<PaginatedResponse<ChannelMemberResponse>>, ApiError> {
    let channel = configurable_channel(&state, parse_channel_id(&channel_id)?).await?;
    let members = db::channels::list_members(&state.db, channel.id).await?;
    Ok(Json(PaginatedResponse {
        items: members.iter().map(member_to_response).collect(),
        cursor: None,
    }))
}

async fn get_channel_member(
    _admin: AdminUser,
    State(state): State<AppState>,
    Path((channel_id, user_id)): Path<(String, String)>,
) -> Result<Json<ChannelMemberResponse>, ApiError> {
    let channel = configurable_channel(&state, parse_channel_id(&channel_id)?).await?;
    let member = db::channels::find_member(&state.db, channel.id, parse_user_id(&user_id)?)
        .await?
        .ok_or_else(|| ApiError::NotFound("Member".into()))?;
    Ok(Json(member_to_response(&member)))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdminAddMemberRequest {
    user_id: String,
    #[serde(default)]
    role: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdminUpdateMemberRequest {
    role: String,
}

/// `member` or `moderator`: a channel's owner is whoever created it through
/// the UI, never assigned. A guest only reads and sends, so cannot moderate.
fn assignable_role(role: &str, user: &db::users::UserRow) -> Result<&'static str, ApiError> {
    let role = match role {
        "member" => "member",
        "moderator" => "moderator",
        _ => {
            return Err(ApiError::BadRequest(
                "role must be 'member' or 'moderator'".into(),
            ));
        }
    };
    if role == "moderator"
        && burst_core::permissions::InstanceRole::parse(&user.role)
            == burst_core::permissions::InstanceRole::Guest
    {
        return Err(ApiError::BadRequest(
            "a guest cannot moderate a channel".into(),
        ));
    }
    Ok(role)
}

/// Adds a member. An existing membership is a conflict, not a success, so a
/// declarative client creating one it should have imported finds out.
async fn add_channel_member(
    admin: AdminUser,
    State(state): State<AppState>,
    Path(channel_id): Path<String>,
    Json(body): Json<AdminAddMemberRequest>,
) -> Result<(axum::http::StatusCode, Json<ChannelMemberResponse>), ApiError> {
    let channel = configurable_channel(&state, parse_channel_id(&channel_id)?).await?;
    let user = db::users::find_by_id(&state.db, parse_user_id(&body.user_id)?)
        .await?
        .filter(|u| u.deactivated_at.is_none())
        .ok_or_else(|| ApiError::NotFound("User".into()))?;
    let role = assignable_role(body.role.as_deref().unwrap_or("member"), &user)?;
    if db::channels::find_member(&state.db, channel.id, user.id)
        .await?
        .is_some()
    {
        return Err(ApiError::Conflict(
            "already a member of this channel".into(),
        ));
    }

    let member = db::channels::add_member(&state.db, channel.id, user.id, role).await?;
    services_broadcast_joined(&state, channel.id, user.id).await;
    audit(
        &state,
        admin.actor(),
        "channel.member_added",
        "channel",
        channel.id,
        serde_json::json!({ "user_id": burst_core::id::format_user_id(user.id), "role": role }),
    )
    .await?;
    Ok((
        axum::http::StatusCode::CREATED,
        Json(member_to_response(&member)),
    ))
}

async fn services_broadcast_joined(state: &AppState, channel: uuid::Uuid, user: uuid::Uuid) {
    crate::services::broadcast(
        state,
        crate::ws::ServerEvent::ChannelJoined {
            event_id: burst_core::id::new_id().to_string(),
            channel_id: burst_core::id::format_channel_id(channel),
            user_id: burst_core::id::format_user_id(user),
        },
    )
    .await;
}

async fn update_channel_member(
    admin: AdminUser,
    State(state): State<AppState>,
    Path((channel_id, user_id)): Path<(String, String)>,
    Json(body): Json<AdminUpdateMemberRequest>,
) -> Result<Json<ChannelMemberResponse>, ApiError> {
    let channel = configurable_channel(&state, parse_channel_id(&channel_id)?).await?;
    let user_id = parse_user_id(&user_id)?;
    let current = db::channels::find_member(&state.db, channel.id, user_id)
        .await?
        .ok_or_else(|| ApiError::NotFound("Member".into()))?;
    if current.role == "owner" {
        return Err(ApiError::Conflict(
            "the channel owner's role cannot change".into(),
        ));
    }
    if current.binding_id.is_some() {
        return Err(ApiError::Conflict(
            crate::services::group_bindings::OWNED_BY_BINDING.into(),
        ));
    }
    let user = db::users::find_by_id(&state.db, user_id)
        .await?
        .ok_or_else(|| ApiError::NotFound("User".into()))?;
    let role = assignable_role(&body.role, &user)?;

    let updated = db::channels::update_member_role(&state.db, channel.id, user_id, role)
        .await?
        .ok_or_else(|| ApiError::NotFound("Member".into()))?;
    if current.role != role {
        crate::services::broadcast(
            &state,
            crate::ws::ServerEvent::ChannelUpdated {
                event_id: burst_core::id::new_id().to_string(),
                channel_id: burst_core::id::format_channel_id(channel.id),
            },
        )
        .await;
        audit(
            &state,
            admin.actor(),
            "channel.member_role_changed",
            "channel",
            channel.id,
            serde_json::json!({ "user_id": burst_core::id::format_user_id(user_id), "role": role }),
        )
        .await?;
    }
    Ok(Json(member_to_response(&updated)))
}

async fn remove_channel_member(
    admin: AdminUser,
    State(state): State<AppState>,
    Path((channel_id, user_id)): Path<(String, String)>,
) -> Result<axum::http::StatusCode, ApiError> {
    let channel = configurable_channel(&state, parse_channel_id(&channel_id)?).await?;
    let user_id = parse_user_id(&user_id)?;
    let member = db::channels::find_member(&state.db, channel.id, user_id)
        .await?
        .ok_or_else(|| ApiError::NotFound("Member".into()))?;
    if member.role == "owner" {
        return Err(ApiError::Conflict(
            "the channel owner cannot be removed".into(),
        ));
    }
    if member.binding_id.is_some() {
        return Err(ApiError::Conflict(
            crate::services::group_bindings::OWNED_BY_BINDING.into(),
        ));
    }

    db::channels::remove_member(&state.db, channel.id, user_id).await?;
    announce_left(&state, channel.id, user_id).await;
    audit(
        &state,
        admin.actor(),
        "channel.member_removed",
        "channel",
        channel.id,
        serde_json::json!({ "user_id": burst_core::id::format_user_id(user_id) }),
    )
    .await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

// ── Group bindings ──
//
// Channel membership granted from the identity provider's groups (ADR-017).
// Creating or changing a binding applies it at once to every user Burst has
// seen with the group; deleting it removes the memberships it granted.

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GroupBindingResponse {
    id: String,
    channel_id: String,
    group: String,
    role: String,
    created_at: String,
}

fn binding_to_response(row: &db::group_bindings::GroupBindingRow) -> GroupBindingResponse {
    GroupBindingResponse {
        id: crate::services::group_bindings::format_id(row.id),
        channel_id: burst_core::id::format_channel_id(row.channel_id),
        group: row.group_name.clone(),
        role: row.role.clone(),
        created_at: rfc3339(row.created_at),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateGroupBindingRequest {
    group: String,
    #[serde(default)]
    role: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateGroupBindingRequest {
    role: String,
}

fn binding_role(role: &str) -> Result<&'static str, ApiError> {
    match role {
        "member" => Ok("member"),
        "moderator" => Ok("moderator"),
        _ => Err(ApiError::BadRequest(
            "role must be 'member' or 'moderator'".into(),
        )),
    }
}

async fn find_binding(
    state: &AppState,
    channel_id: &str,
    binding_id: &str,
) -> Result<db::group_bindings::GroupBindingRow, ApiError> {
    let channel = configurable_channel(state, parse_channel_id(channel_id)?).await?;
    let id = crate::services::parse_id(binding_id, "gb_", "group binding")?;
    db::group_bindings::find(&state.db, channel.id, id)
        .await?
        .ok_or_else(|| ApiError::NotFound("Group binding".into()))
}

async fn list_group_bindings(
    _admin: AdminUser,
    State(state): State<AppState>,
    Path(channel_id): Path<String>,
) -> Result<Json<PaginatedResponse<GroupBindingResponse>>, ApiError> {
    let channel = configurable_channel(&state, parse_channel_id(&channel_id)?).await?;
    let bindings = db::group_bindings::list_for_channel(&state.db, channel.id).await?;
    Ok(Json(PaginatedResponse {
        items: bindings.iter().map(binding_to_response).collect(),
        cursor: None,
    }))
}

async fn get_group_binding(
    _admin: AdminUser,
    State(state): State<AppState>,
    Path((channel_id, binding_id)): Path<(String, String)>,
) -> Result<Json<GroupBindingResponse>, ApiError> {
    let binding = find_binding(&state, &channel_id, &binding_id).await?;
    Ok(Json(binding_to_response(&binding)))
}

async fn create_group_binding(
    admin: AdminUser,
    State(state): State<AppState>,
    Path(channel_id): Path<String>,
    Json(body): Json<CreateGroupBindingRequest>,
) -> Result<(axum::http::StatusCode, Json<GroupBindingResponse>), ApiError> {
    let channel = configurable_channel(&state, parse_channel_id(&channel_id)?).await?;
    let group = body.group.trim();
    if group.is_empty() || group.chars().count() > 256 {
        return Err(ApiError::BadRequest(
            "group must be 1-256 characters".into(),
        ));
    }
    let role = binding_role(body.role.as_deref().unwrap_or("member"))?;
    if db::group_bindings::find_by_group(&state.db, channel.id, group)
        .await?
        .is_some()
    {
        return Err(ApiError::Conflict(
            "the channel already has a binding for this group".into(),
        ));
    }

    let binding = db::group_bindings::create(
        &state.db,
        burst_core::id::new_id(),
        channel.id,
        group,
        role,
        admin.user_id,
    )
    .await?;
    crate::services::group_bindings::apply_group(&state, group).await?;
    audit(
        &state,
        admin.actor(),
        "channel.group_binding_created",
        "channel",
        channel.id,
        serde_json::json!({ "group": group, "role": role }),
    )
    .await?;
    Ok((
        axum::http::StatusCode::CREATED,
        Json(binding_to_response(&binding)),
    ))
}

async fn update_group_binding(
    admin: AdminUser,
    State(state): State<AppState>,
    Path((channel_id, binding_id)): Path<(String, String)>,
    Json(body): Json<UpdateGroupBindingRequest>,
) -> Result<Json<GroupBindingResponse>, ApiError> {
    let binding = find_binding(&state, &channel_id, &binding_id).await?;
    let role = binding_role(&body.role)?;
    if binding.role == role {
        return Ok(Json(binding_to_response(&binding)));
    }
    let updated = db::group_bindings::update_role(&state.db, binding.id, role)
        .await?
        .ok_or_else(|| ApiError::NotFound("Group binding".into()))?;
    crate::services::group_bindings::apply_group(&state, &updated.group_name).await?;
    audit(
        &state,
        admin.actor(),
        "channel.group_binding_changed",
        "channel",
        updated.channel_id,
        serde_json::json!({ "group": updated.group_name, "role": role }),
    )
    .await?;
    Ok(Json(binding_to_response(&updated)))
}

async fn delete_group_binding(
    admin: AdminUser,
    State(state): State<AppState>,
    Path((channel_id, binding_id)): Path<(String, String)>,
) -> Result<axum::http::StatusCode, ApiError> {
    let binding = find_binding(&state, &channel_id, &binding_id).await?;
    // First the memberships it granted, while they still name it.
    crate::services::group_bindings::release(&state, &binding).await?;
    db::group_bindings::delete(&state.db, binding.id).await?;
    audit(
        &state,
        admin.actor(),
        "channel.group_binding_deleted",
        "channel",
        binding.channel_id,
        serde_json::json!({ "group": binding.group_name }),
    )
    .await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

// ── Custom emoji management ──

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomEmojiResponse {
    pub id: String,
    pub shortcode: String,
    pub image_url: String,
    pub created_by: String,
    pub created_at: String,
}

fn emoji_to_response(row: &db::custom_emojis::CustomEmojiRow) -> CustomEmojiResponse {
    CustomEmojiResponse {
        id: row.id.to_string(),
        shortcode: row.shortcode.clone(),
        image_url: format!("/api/emojis/{}/image", row.id),
        created_by: burst_core::id::format_user_id(row.created_by),
        created_at: rfc3339(row.created_at),
    }
}

async fn get_emoji(
    _admin: AdminUser,
    State(state): State<AppState>,
    Path(emoji_id): Path<String>,
) -> Result<Json<CustomEmojiResponse>, ApiError> {
    let emoji = db::custom_emojis::find_by_id(&state.db, parse_emoji_id(&emoji_id)?)
        .await?
        .ok_or_else(|| ApiError::NotFound("Emoji".into()))?;
    Ok(Json(emoji_to_response(&emoji)))
}

/// Public endpoint: list all custom emojis (for the emoji picker).
async fn list_emojis(
    _auth: AuthUser,
    State(state): State<AppState>,
) -> Result<Json<PaginatedResponse<CustomEmojiResponse>>, ApiError> {
    let emojis = db::custom_emojis::list(&state.db).await?;
    let items = emojis.iter().map(emoji_to_response).collect();
    Ok(Json(PaginatedResponse {
        items,
        cursor: None,
    }))
}

/// Admin endpoint: list all custom emojis.
async fn list_emojis_admin(
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Result<Json<PaginatedResponse<CustomEmojiResponse>>, ApiError> {
    let emojis = db::custom_emojis::list(&state.db).await?;
    let items = emojis.iter().map(emoji_to_response).collect();
    Ok(Json(PaginatedResponse {
        items,
        cursor: None,
    }))
}

/// Largest custom emoji image, in bytes.
const EMOJI_MAX_BYTES: u64 = 256 * 1024;

/// Read limits for an emoji form: the image up to `EMOJI_MAX_BYTES`, the
/// shortcode and any other field up to 1 KiB.
fn emoji_form_limits() -> multer::SizeLimit {
    multer::SizeLimit::new()
        .whole_stream(EMOJI_MAX_BYTES + 64 * 1024)
        .per_field(1024)
        .for_field("image", EMOJI_MAX_BYTES)
}

async fn create_emoji(
    admin: AdminUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    body: axum::body::Body,
) -> Result<(axum::http::StatusCode, Json<CustomEmojiResponse>), ApiError> {
    let content_type = headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    if !content_type.starts_with("multipart/form-data") {
        return Err(ApiError::BadRequest("expected multipart/form-data".into()));
    }

    let boundary = multer::parse_boundary(content_type)
        .map_err(|_| ApiError::BadRequest("missing multipart boundary".into()))?;
    let stream = body.into_data_stream();
    let constraints = multer::Constraints::new().size_limit(emoji_form_limits());
    let mut multipart = multer::Multipart::with_constraints(stream, boundary, constraints);

    let mut shortcode = String::new();
    let mut image_data: Option<Bytes> = None;
    let mut image_ct = String::new();

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| ApiError::from_multipart("multipart error", e))?
    {
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "shortcode" => {
                shortcode = field
                    .text()
                    .await
                    .map_err(|e| ApiError::from_multipart("invalid shortcode", e))?;
            }
            "image" => {
                image_ct = field
                    .content_type()
                    .map(|ct| ct.to_string())
                    .unwrap_or_else(|| "image/png".into());
                image_data = Some(field.bytes().await.map_err(|e| match e {
                    multer::Error::FieldSizeExceeded { .. } => {
                        ApiError::PayloadTooLarge("emoji image must be under 256 KB".into())
                    }
                    e => ApiError::from_multipart("failed to read image", e),
                })?);
            }
            _ => {}
        }
    }

    // Validate shortcode
    let shortcode = shortcode.trim().to_lowercase();
    if shortcode.len() < 2 || shortcode.len() > 32 {
        return Err(ApiError::BadRequest(
            "shortcode must be 2-32 characters".into(),
        ));
    }
    if !shortcode
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(ApiError::BadRequest(
            "shortcode must contain only alphanumeric characters and underscores".into(),
        ));
    }

    let data = image_data.ok_or_else(|| ApiError::BadRequest("image field is required".into()))?;

    if !image_ct.starts_with("image/") {
        return Err(ApiError::BadRequest(
            "image must have an image/* content type".into(),
        ));
    }

    // Store image
    let emoji_id = burst_core::id::new_id();
    let ext = match image_ct.as_str() {
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        _ => "png",
    };
    let storage_key = format!("emojis/{emoji_id}.{ext}");
    state
        .storage
        .put(&storage_key, data, &image_ct)
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;

    let emoji =
        db::custom_emojis::create(&state.db, emoji_id, &shortcode, &storage_key, admin.user_id)
            .await?;

    db::audit_log::insert(
        &state.db,
        burst_core::id::new_id(),
        admin.actor(),
        "emoji.created",
        "emoji",
        emoji_id,
        Some(serde_json::json!({ "shortcode": shortcode })),
    )
    .await?;

    Ok((
        axum::http::StatusCode::CREATED,
        Json(emoji_to_response(&emoji)),
    ))
}

fn parse_emoji_id(s: &str) -> Result<uuid::Uuid, ApiError> {
    uuid::Uuid::parse_str(s).map_err(|_| ApiError::BadRequest("invalid emoji ID".into()))
}

/// The image of a custom emoji, for any signed-in user. Emojis are workspace
/// wide, so there is no membership check. The CSP and `nosniff` keep an SVG
/// from running script when opened directly.
async fn emoji_image(
    _auth: QueryTokenAuthUser,
    State(state): State<AppState>,
    Path(emoji_id): Path<String>,
) -> Result<axum::response::Response, ApiError> {
    use axum::http::header;
    use axum::response::IntoResponse;

    let id = parse_emoji_id(&emoji_id)?;
    let emoji = db::custom_emojis::find_by_id(&state.db, id)
        .await?
        .ok_or_else(|| ApiError::NotFound("Emoji".into()))?;
    let (data, content_type) = state
        .storage
        .get(&emoji.image_url)
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;

    Ok((
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "private, max-age=86400".to_string()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; style-src 'unsafe-inline'; sandbox".to_string(),
            ),
        ],
        data,
    )
        .into_response())
}

async fn delete_emoji(
    admin: AdminUser,
    State(state): State<AppState>,
    Path(emoji_id): Path<String>,
) -> Result<axum::http::StatusCode, ApiError> {
    let id = parse_emoji_id(&emoji_id)?;
    let storage_key = db::custom_emojis::delete(&state.db, id)
        .await?
        .ok_or_else(|| ApiError::NotFound("Emoji".into()))?;
    // The emoji is gone either way; a file left behind only costs space.
    if let Err(e) = state.storage.delete(&storage_key).await {
        tracing::warn!(error = %e, key = %storage_key, "could not delete an emoji image");
    }

    db::audit_log::insert(
        &state.db,
        burst_core::id::new_id(),
        admin.actor(),
        "emoji.deleted",
        "emoji",
        id,
        None,
    )
    .await?;

    Ok(axum::http::StatusCode::NO_CONTENT)
}

// ── Bot management ──

async fn list_bots(
    _integration: IntegrationUser,
    State(state): State<AppState>,
) -> Result<Json<PaginatedResponse<AdminUserResponse>>, ApiError> {
    let bots = db::users::list_bots(&state.db).await?;
    let items = bots.iter().map(user_to_response).collect();
    Ok(Json(PaginatedResponse {
        items,
        cursor: None,
    }))
}

async fn get_bot(
    _integration: IntegrationUser,
    State(state): State<AppState>,
    Path(bot_id): Path<String>,
) -> Result<Json<AdminUserResponse>, ApiError> {
    let bot = db::users::find_by_id(&state.db, parse_user_id(&bot_id)?)
        .await?
        .filter(|u| u.is_bot)
        .ok_or_else(|| ApiError::NotFound("Bot".into()))?;
    Ok(Json(user_to_response(&bot)))
}

// ── API keys ──
//
// Credentials a bot authenticates with, so bots and declarative clients work
// without the gateway (ADR-017). A key acts as its bot, with the bot's role,
// so only admins issue them.

fn format_key_id(id: uuid::Uuid) -> String {
    format!("key_{id}")
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ApiKeyResponse {
    id: String,
    bot_id: String,
    name: String,
    /// The key's first characters, to tell it apart; never the key itself.
    prefix: String,
    created_at: String,
    expires_at: Option<String>,
    last_used_at: Option<String>,
}

fn key_to_response(row: &db::api_keys::ApiKeyRow) -> ApiKeyResponse {
    ApiKeyResponse {
        id: format_key_id(row.id),
        bot_id: burst_core::id::format_user_id(row.user_id),
        name: row.name.clone(),
        prefix: row.prefix.clone(),
        created_at: rfc3339(row.created_at),
        expires_at: row.expires_at.map(rfc3339),
        last_used_at: row.last_used_at.map(rfc3339),
    }
}

/// A newly issued key: the only response that carries the key itself.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct IssuedApiKeyResponse {
    #[serde(flatten)]
    key: ApiKeyResponse,
    secret: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateApiKeyRequest {
    name: String,
    #[serde(default, with = "burst_core::time::utc::option")]
    expires_at: Option<jiff::Timestamp>,
}

async fn find_bot(state: &AppState, raw_id: &str) -> Result<db::users::UserRow, ApiError> {
    db::users::find_by_id(&state.db, parse_user_id(raw_id)?)
        .await?
        .filter(|u| u.is_bot)
        .ok_or_else(|| ApiError::NotFound("Bot".into()))
}

fn parse_key_id(raw: &str) -> Result<uuid::Uuid, ApiError> {
    crate::services::parse_id(raw, "key_", "API key")
}

async fn list_bot_keys(
    _admin: AdminUser,
    State(state): State<AppState>,
    Path(bot_id): Path<String>,
) -> Result<Json<PaginatedResponse<ApiKeyResponse>>, ApiError> {
    let bot = find_bot(&state, &bot_id).await?;
    let keys = db::api_keys::list_for_user(&state.db, bot.id).await?;
    Ok(Json(PaginatedResponse {
        items: keys.iter().map(key_to_response).collect(),
        cursor: None,
    }))
}

async fn get_bot_key(
    _admin: AdminUser,
    State(state): State<AppState>,
    Path((bot_id, key_id)): Path<(String, String)>,
) -> Result<Json<ApiKeyResponse>, ApiError> {
    let bot = find_bot(&state, &bot_id).await?;
    let key = db::api_keys::find_for_user(&state.db, bot.id, parse_key_id(&key_id)?)
        .await?
        .ok_or_else(|| ApiError::NotFound("API key".into()))?;
    Ok(Json(key_to_response(&key)))
}

async fn create_bot_key(
    admin: AdminUser,
    State(state): State<AppState>,
    Path(bot_id): Path<String>,
    Json(body): Json<CreateApiKeyRequest>,
) -> Result<(axum::http::StatusCode, Json<IssuedApiKeyResponse>), ApiError> {
    let bot = find_bot(&state, &bot_id).await?;
    if bot.deactivated_at.is_some() {
        return Err(ApiError::BadRequest(
            "the bot is deactivated; its keys would not authenticate".into(),
        ));
    }
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > 64 {
        return Err(ApiError::BadRequest("name must be 1-64 characters".into()));
    }
    if body.expires_at.is_some_and(|t| t <= jiff::Timestamp::now()) {
        return Err(ApiError::BadRequest(
            "expiresAt must be in the future".into(),
        ));
    }

    let issued = crate::auth::api_key::generate();
    let row = db::api_keys::create(
        &state.db,
        &db::api_keys::NewApiKey {
            id: burst_core::id::new_id(),
            user_id: bot.id,
            name,
            prefix: &issued.prefix,
            secret_hash: &issued.hash,
            created_by: admin.user_id,
            expires_at: body.expires_at,
        },
    )
    .await?;
    audit(
        &state,
        admin.actor(),
        "api_key.created",
        "api_key",
        row.id,
        serde_json::json!({ "bot_id": burst_core::id::format_user_id(bot.id), "name": name }),
    )
    .await?;
    Ok((
        axum::http::StatusCode::CREATED,
        Json(IssuedApiKeyResponse {
            key: key_to_response(&row),
            secret: issued.secret,
        }),
    ))
}

async fn revoke_bot_key(
    admin: AdminUser,
    State(state): State<AppState>,
    Path((bot_id, key_id)): Path<(String, String)>,
) -> Result<axum::http::StatusCode, ApiError> {
    let bot = find_bot(&state, &bot_id).await?;
    let key_id = parse_key_id(&key_id)?;
    if !db::api_keys::revoke(&state.db, bot.id, key_id).await? {
        return Err(ApiError::NotFound("API key".into()));
    }
    audit(
        &state,
        admin.actor(),
        "api_key.revoked",
        "api_key",
        key_id,
        serde_json::json!({ "bot_id": burst_core::id::format_user_id(bot.id) }),
    )
    .await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateBotRequest {
    username: String,
    display_name: String,
}

async fn create_bot(
    integration: IntegrationUser,
    State(state): State<AppState>,
    Json(body): Json<CreateBotRequest>,
) -> Result<(axum::http::StatusCode, Json<AdminUserResponse>), ApiError> {
    // The rules of CreateBotRequest.username in the spec, which the gateway
    // also applies: the username is stored as given.
    let username = body.username.as_str();
    if username.is_empty() || username.len() > 64 {
        return Err(ApiError::BadRequest(
            "username must be 1-64 characters".into(),
        ));
    }
    if !username
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    {
        return Err(ApiError::BadRequest(
            "username must contain only lowercase letters, digits, underscores, or hyphens".into(),
        ));
    }

    let display_name = body.display_name.trim().to_string();
    if display_name.is_empty() {
        return Err(ApiError::BadRequest("displayName cannot be empty".into()));
    }

    // Check uniqueness.
    if db::users::find_by_username(&state.db, username)
        .await?
        .is_some()
    {
        return Err(ApiError::Conflict("username already taken".into()));
    }

    let id = burst_core::id::new_id();
    let user = db::users::create_bot(&state.db, id, username, &display_name).await?;

    db::audit_log::insert(
        &state.db,
        burst_core::id::new_id(),
        integration.actor(),
        "bot.created",
        "user",
        id,
        Some(serde_json::json!({ "username": username })),
    )
    .await?;

    Ok((
        axum::http::StatusCode::CREATED,
        Json(user_to_response(&user)),
    ))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateBotRequest {
    display_name: Option<String>,
}

async fn update_bot(
    integration: IntegrationUser,
    State(state): State<AppState>,
    Path(bot_id): Path<String>,
    Json(body): Json<UpdateBotRequest>,
) -> Result<Json<AdminUserResponse>, ApiError> {
    let uid = parse_user_id(&bot_id)?;
    let user = db::users::find_by_id(&state.db, uid)
        .await?
        .ok_or_else(|| ApiError::NotFound("Bot".into()))?;

    if !user.is_bot {
        return Err(ApiError::BadRequest("user is not a bot".into()));
    }

    let display_name = body.display_name.as_deref().map(str::trim);
    if display_name == Some("") {
        return Err(ApiError::BadRequest("displayName cannot be empty".into()));
    }

    let updated = db::users::update(
        &state.db,
        uid,
        &db::users::UpdateUser {
            display_name: display_name.map(String::from),
            email: None,
            avatar_url: None,
            status_text: None,
        },
    )
    .await?
    .ok_or_else(|| ApiError::NotFound("Bot".into()))?;

    db::audit_log::insert(
        &state.db,
        burst_core::id::new_id(),
        integration.actor(),
        "bot.updated",
        "user",
        uid,
        None,
    )
    .await?;

    Ok(Json(user_to_response(&updated)))
}

async fn delete_bot(
    integration: IntegrationUser,
    State(state): State<AppState>,
    Path(bot_id): Path<String>,
) -> Result<axum::http::StatusCode, ApiError> {
    let uid = parse_user_id(&bot_id)?;
    let user = db::users::find_by_id(&state.db, uid)
        .await?
        .ok_or_else(|| ApiError::NotFound("Bot".into()))?;

    if !user.is_bot {
        return Err(ApiError::BadRequest("user is not a bot".into()));
    }

    db::users::deactivate(&state.db, uid).await?;

    db::audit_log::insert(
        &state.db,
        burst_core::id::new_id(),
        integration.actor(),
        "bot.deactivated",
        "user",
        uid,
        None,
    )
    .await?;

    Ok(axum::http::StatusCode::NO_CONTENT)
}

// ── Audit log ──

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuditLogParams {
    #[serde(flatten)]
    pagination: PaginationParams,
    target_type: Option<String>,
}

async fn list_audit_log(
    _admin: AdminUser,
    State(state): State<AppState>,
    Query(params): Query<AuditLogParams>,
) -> Result<Json<PaginatedResponse<AuditLogResponse>>, ApiError> {
    let limit = params.pagination.clamped_limit();
    let entries = db::audit_log::list(
        &state.db,
        params.target_type.as_deref(),
        params.pagination.cursor_uuid(),
        limit + 1,
    )
    .await?;

    let has_more = entries.len() as i64 > limit;
    let items: Vec<_> = entries
        .iter()
        .take(limit as usize)
        .map(|e| AuditLogResponse {
            id: e.id.to_string(),
            user_id: e.user_id.map(burst_core::id::format_user_id),
            action: e.action.clone(),
            target_type: e.target_type.clone(),
            target_id: e.target_id.to_string(),
            metadata: e.metadata.clone(),
            created_at: rfc3339(e.created_at),
            api_key_id: e.api_key_id.map(format_key_id),
        })
        .collect();

    let cursor = if has_more {
        items.last().map(|e| e.id.clone())
    } else {
        None
    };

    Ok(Json(PaginatedResponse { items, cursor }))
}

// ── Data exports ──

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResponse {
    pub id: String,
    pub scope: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<String>,
    pub status: String,
    pub requested_by: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<String>,
}

fn export_to_response(row: &db::exports::ExportRow) -> ExportResponse {
    ExportResponse {
        id: burst_core::id::format_export_id(row.id),
        scope: row.scope.clone(),
        channel_id: row.channel_id.map(burst_core::id::format_channel_id),
        status: row.status.clone(),
        requested_by: burst_core::id::format_user_id(row.requested_by),
        size_bytes: row.size_bytes,
        error: row.error.clone(),
        created_at: rfc3339(row.created_at),
        completed_at: row.completed_at.map(rfc3339),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateExportRequest {
    /// One channel; the whole instance when absent.
    channel_id: Option<String>,
}

/// Exports that stopped making progress are failed first, so they neither
/// show as running nor block a new export.
async fn fail_stalled_exports(state: &AppState) -> Result<(), ApiError> {
    let before = jiff::Timestamp::now() - crate::services::export::STALL_AFTER;
    db::exports::fail_stalled(&state.db, before).await?;
    Ok(())
}

fn parse_export_id(raw: &str) -> Result<uuid::Uuid, ApiError> {
    burst_core::id::parse_prefixed_id(raw, "exp_")
        .ok_or_else(|| ApiError::BadRequest("invalid export ID".into()))
}

async fn create_export(
    admin: AdminUser,
    State(state): State<AppState>,
    body: Option<Json<CreateExportRequest>>,
) -> Result<(axum::http::StatusCode, Json<ExportResponse>), ApiError> {
    let channel_id = match body.and_then(|Json(b)| b.channel_id) {
        Some(raw) => {
            let id = crate::services::parse_id(&raw, "ch_", "channel")?;
            db::channels::find_by_id(&state.db, id)
                .await?
                .ok_or_else(|| ApiError::NotFound("Channel".into()))?;
            Some(id)
        }
        None => None,
    };

    fail_stalled_exports(&state).await?;
    let export = db::exports::create(
        &state.db,
        burst_core::id::new_id(),
        admin.user_id,
        channel_id,
    )
    .await?
    .ok_or_else(|| ApiError::Conflict("an export is already in progress".into()))?;

    db::audit_log::insert(
        &state.db,
        burst_core::id::new_id(),
        admin.actor(),
        "export.requested",
        "export",
        export.id,
        Some(serde_json::json!({
            "scope": export.scope,
            "channelId": channel_id.map(burst_core::id::format_channel_id),
        })),
    )
    .await?;

    let response = export_to_response(&export);
    crate::services::export::spawn(state, export);
    Ok((axum::http::StatusCode::ACCEPTED, Json(response)))
}

async fn list_exports(
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Result<Json<PaginatedResponse<ExportResponse>>, ApiError> {
    fail_stalled_exports(&state).await?;
    let rows = db::exports::list(&state.db, 50).await?;
    Ok(Json(PaginatedResponse {
        items: rows.iter().map(export_to_response).collect(),
        cursor: None,
    }))
}

async fn get_export(
    _admin: AdminUser,
    State(state): State<AppState>,
    Path(export_id): Path<String>,
) -> Result<Json<ExportResponse>, ApiError> {
    fail_stalled_exports(&state).await?;
    let export = db::exports::find(&state.db, parse_export_id(&export_id)?)
        .await?
        .ok_or_else(|| ApiError::NotFound("Export".into()))?;
    Ok(Json(export_to_response(&export)))
}

async fn download_export(
    admin: AdminUser,
    State(state): State<AppState>,
    Path(export_id): Path<String>,
) -> Result<axum::response::Response, ApiError> {
    let export = db::exports::find(&state.db, parse_export_id(&export_id)?)
        .await?
        .ok_or_else(|| ApiError::NotFound("Export".into()))?;
    let key = match (export.status.as_str(), &export.storage_key) {
        ("completed", Some(key)) => key.clone(),
        _ => return Err(ApiError::Conflict("the export is not complete".into())),
    };
    let (stream, len) = state.storage.get_stream(&key).await.map_err(|e| match e {
        crate::storage::StorageError::NotFound(_) => ApiError::NotFound("Export file".into()),
        e => ApiError::Internal(e.to_string()),
    })?;

    db::audit_log::insert(
        &state.db,
        burst_core::id::new_id(),
        admin.actor(),
        "export.downloaded",
        "export",
        export.id,
        None,
    )
    .await?;

    let file_name = format!(
        "burst-export-{}-{}.zip",
        export.created_at.to_jiff().strftime("%Y%m%d"),
        &export.id.simple().to_string()[..8]
    );
    let mut response = axum::response::Response::builder()
        .header(axum::http::header::CONTENT_TYPE, "application/zip")
        .header(
            axum::http::header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{file_name}\""),
        );
    if let Some(len) = len {
        response = response.header(axum::http::header::CONTENT_LENGTH, len);
    }
    response
        .body(axum::body::Body::from_stream(stream))
        .map_err(|e| ApiError::Internal(e.to_string()))
}

async fn delete_export(
    admin: AdminUser,
    State(state): State<AppState>,
    Path(export_id): Path<String>,
) -> Result<axum::http::StatusCode, ApiError> {
    fail_stalled_exports(&state).await?;
    let export = db::exports::find(&state.db, parse_export_id(&export_id)?)
        .await?
        .ok_or_else(|| ApiError::NotFound("Export".into()))?;
    if matches!(export.status.as_str(), "pending" | "running") {
        return Err(ApiError::Conflict("the export is still in progress".into()));
    }
    if let Some(key) = &export.storage_key {
        state
            .storage
            .delete(key)
            .await
            .map_err(|e| ApiError::Internal(e.to_string()))?;
    }
    db::exports::delete(&state.db, export.id).await?;
    db::audit_log::insert(
        &state.db,
        burst_core::id::new_id(),
        admin.actor(),
        "export.deleted",
        "export",
        export.id,
        None,
    )
    .await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}
