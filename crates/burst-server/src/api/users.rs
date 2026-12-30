use axum::extract::{Path, Query, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use burst_core::dnd::{DoNotDisturb, Schedule};
use burst_core::time::rfc3339;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::api::PaginatedResponse;
use crate::api::extractors::{AuthUser, PaginationParams, QueryTokenAuthUser};
use crate::db;
use crate::error::ApiError;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/users", get(list_users))
        .route("/users/{user_id}", get(get_user))
        .route("/users/me", get(get_me).patch(update_me))
        .route("/users/me/password", put(change_password))
        .route("/users/me/avatar", put(set_avatar).delete(remove_avatar))
        .route("/users/{user_id}/avatar", get(get_avatar))
        .route("/users/me/status", put(set_status).delete(clear_status))
        .route(
            "/users/me/do-not-disturb",
            get(get_do_not_disturb).put(set_do_not_disturb),
        )
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserResponse {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub email: Option<String>,
    pub avatar_url: Option<String>,
    pub role: String,
    pub status: String,
    pub status_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_emoji: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_expires_at: Option<String>,
    /// When the user's current quiet period ends; absent when not quiet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub do_not_disturb_until: Option<String>,
    pub is_bot: bool,
    pub created_at: String,
}

/// A status past its expiry is reported as no status.
fn user_to_response(row: &db::users::UserRow) -> UserResponse {
    let status = burst_core::status::is_active(
        row.status_expires_at.map(Into::into),
        jiff::Timestamp::now(),
    );
    UserResponse {
        id: burst_core::id::format_user_id(row.id),
        username: row.username.clone(),
        display_name: row.display_name.clone(),
        email: row.email.clone(),
        avatar_url: row.avatar_url.clone(),
        role: row.role.clone(),
        status: row.status.clone(),
        status_text: row.status_text.clone().filter(|_| status),
        status_emoji: row.status_emoji.clone().filter(|_| status),
        status_expires_at: row.status_expires_at.filter(|_| status).map(rfc3339),
        do_not_disturb_until: row
            .do_not_disturb()
            .quiet_until(jiff::Timestamp::now())
            .map(rfc3339),
        is_bot: row.is_bot,
        created_at: rfc3339(row.created_at),
    }
}

async fn list_users(
    _auth: AuthUser,
    State(state): State<AppState>,
    Query(params): Query<PaginationParams>,
) -> Result<Json<PaginatedResponse<UserResponse>>, ApiError> {
    let limit = params.clamped_limit();
    let users = db::users::list(&state.db, params.cursor_uuid(), limit + 1).await?;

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

async fn get_user(
    _auth: AuthUser,
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> Result<Json<UserResponse>, ApiError> {
    let id = burst_core::id::parse_prefixed_id(&user_id, "usr_")
        .or_else(|| Uuid::parse_str(&user_id).ok())
        .ok_or_else(|| ApiError::BadRequest("invalid user ID".into()))?;

    let user = db::users::find_by_id(&state.db, id)
        .await?
        .ok_or_else(|| ApiError::NotFound("User".into()))?;

    Ok(Json(user_to_response(&user)))
}

async fn get_me(
    auth: AuthUser,
    State(state): State<AppState>,
) -> Result<Json<UserResponse>, ApiError> {
    let user = db::users::find_by_id(&state.db, auth.user_id)
        .await?
        .ok_or_else(|| ApiError::NotFound("User".into()))?;

    Ok(Json(user_to_response(&user)))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateMeRequest {
    display_name: Option<String>,
    email: Option<String>,
    status_text: Option<String>,
}

async fn update_me(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(body): Json<UpdateMeRequest>,
) -> Result<Json<UserResponse>, ApiError> {
    let email = body
        .email
        .as_deref()
        .map(crate::services::local_accounts::check_email)
        .transpose()?
        .map(str::to_owned);
    if let Some(email) = &email
        && db::users::find_by_email(&state.db, email)
            .await?
            .is_some_and(|other| other.id != auth.user_id)
    {
        return Err(ApiError::Conflict(format!(
            "the email address '{email}' is taken"
        )));
    }
    let update = db::users::UpdateUser {
        display_name: body.display_name,
        email,
        avatar_url: None,
        status_text: body.status_text,
    };

    let status_changed = update.status_text.is_some();
    let user = db::users::update(&state.db, auth.user_id, &update)
        .await?
        .ok_or_else(|| ApiError::NotFound("User".into()))?;

    let response = user_to_response(&user);
    if status_changed {
        announce_status(&state, &response).await;
    }
    Ok(Json(response))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChangePasswordRequest {
    current_password: String,
    new_password: String,
}

/// Changes the caller's password, given the current one, and ends their other
/// sessions. For Burst accounts.
async fn change_password(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(body): Json<ChangePasswordRequest>,
) -> Result<axum::http::StatusCode, ApiError> {
    let local = state
        .local_auth
        .as_ref()
        .ok_or_else(|| ApiError::NotFound("Sign-in with a Burst account".into()))?;
    let user = db::users::find_by_id(&state.db, auth.user_id)
        .await?
        .ok_or_else(|| ApiError::NotFound("User".into()))?;
    crate::services::local_accounts::change_password(
        &state.db,
        local,
        &user,
        &body.current_password,
        &body.new_password,
        auth.session_id,
    )
    .await?;
    tracing::info!(user_id = %user.id, "password changed");
    Ok(axum::http::StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetStatusRequest {
    text: Option<String>,
    emoji: Option<String>,
    expires_at: Option<String>,
}

async fn set_status(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(body): Json<SetStatusRequest>,
) -> Result<Json<UserResponse>, ApiError> {
    let expires_at = body
        .expires_at
        .as_deref()
        .map(|at| {
            burst_core::time::parse_rfc3339(at).ok_or_else(|| {
                ApiError::BadRequest("expiresAt must be an RFC 3339 date-time".into())
            })
        })
        .transpose()?;
    let status = burst_core::status::CustomStatus::new(
        body.text.as_deref(),
        body.emoji.as_deref(),
        expires_at,
        jiff::Timestamp::now(),
    )
    .map_err(|e| ApiError::BadRequest(e.to_string()))?;

    save_status(&state, auth.user_id, Some(&status)).await
}

async fn clear_status(
    auth: AuthUser,
    State(state): State<AppState>,
) -> Result<Json<UserResponse>, ApiError> {
    save_status(&state, auth.user_id, None).await
}

async fn save_status(
    state: &AppState,
    user_id: Uuid,
    status: Option<&burst_core::status::CustomStatus>,
) -> Result<Json<UserResponse>, ApiError> {
    let user = db::users::set_status(&state.db, user_id, status)
        .await?
        .ok_or_else(|| ApiError::NotFound("User".into()))?;
    let response = user_to_response(&user);
    announce_status(state, &response).await;
    Ok(Json(response))
}

/// Tells every connected client the user's status as it now reads.
async fn announce_status(state: &AppState, user: &UserResponse) {
    let event = crate::ws::ServerEvent::UserStatusChanged {
        event_id: burst_core::id::new_id().to_string(),
        user_id: user.id.clone(),
        text: user.status_text.clone(),
        emoji: user.status_emoji.clone(),
        expires_at: user.status_expires_at.clone(),
    };
    crate::services::broadcast(state, event).await;
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleBody {
    /// `HH:MM`, local to `time_zone`.
    pub start: String,
    pub end: String,
    pub days: Vec<String>,
    /// IANA name, e.g. `Europe/Paris`.
    pub time_zone: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoNotDisturbResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snooze_until: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule: Option<ScheduleBody>,
    /// When the current quiet period ends; absent when not quiet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quiet_until: Option<String>,
}

fn dnd_response(dnd: &DoNotDisturb) -> DoNotDisturbResponse {
    let now = jiff::Timestamp::now();
    DoNotDisturbResponse {
        snooze_until: dnd.snooze_until.filter(|at| *at > now).map(rfc3339),
        schedule: dnd.schedule.as_ref().map(|s| ScheduleBody {
            start: s.start.strftime("%H:%M").to_string(),
            end: s.end.strftime("%H:%M").to_string(),
            days: s.day_names().into_iter().map(String::from).collect(),
            time_zone: s.time_zone_name().to_string(),
        }),
        quiet_until: dnd.quiet_until(now).map(rfc3339),
    }
}

async fn get_do_not_disturb(
    auth: AuthUser,
    State(state): State<AppState>,
) -> Result<Json<DoNotDisturbResponse>, ApiError> {
    let user = db::users::find_by_id(&state.db, auth.user_id)
        .await?
        .ok_or_else(|| ApiError::NotFound("User".into()))?;
    Ok(Json(dnd_response(&user.do_not_disturb())))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetDoNotDisturbRequest {
    snooze_until: Option<String>,
    schedule: Option<ScheduleBody>,
}

/// Replaces the whole setting: an omitted snooze or schedule is cleared.
async fn set_do_not_disturb(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(body): Json<SetDoNotDisturbRequest>,
) -> Result<Json<DoNotDisturbResponse>, ApiError> {
    let snooze_until = body
        .snooze_until
        .as_deref()
        .map(|at| {
            burst_core::time::parse_rfc3339(at).ok_or_else(|| {
                ApiError::BadRequest("snoozeUntil must be an RFC 3339 date-time".into())
            })
        })
        .transpose()?;
    if snooze_until.is_some_and(|at| at <= jiff::Timestamp::now()) {
        return Err(ApiError::BadRequest(
            burst_core::dnd::DndError::SnoozeInPast.to_string(),
        ));
    }
    let schedule = body
        .schedule
        .map(|s| Schedule::parse(&s.start, &s.end, &s.days, &s.time_zone))
        .transpose()
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;
    let dnd = DoNotDisturb {
        snooze_until,
        schedule,
    };

    let user = db::users::set_do_not_disturb(&state.db, auth.user_id, &dnd)
        .await?
        .ok_or_else(|| ApiError::NotFound("User".into()))?;
    let response = dnd_response(&user.do_not_disturb());
    crate::services::broadcast(
        &state,
        crate::ws::ServerEvent::UserDndChanged {
            event_id: burst_core::id::new_id().to_string(),
            user_id: burst_core::id::format_user_id(auth.user_id),
            until: response.quiet_until.clone(),
        },
    )
    .await;
    Ok(Json(response))
}

/// JIT provisioning: create or return an existing user from an external identity.
pub async fn jit_provision(
    pool: &sqlx::PgPool,
    external_id: &str,
    username: &str,
    display_name: &str,
    email: Option<&str>,
    role: &str,
) -> Result<Uuid, ApiError> {
    if let Some(user) = db::users::find_by_external_id(pool, external_id).await? {
        return Ok(user.id);
    }

    let id = burst_core::id::new_id();
    let user = db::users::create_or_get_by_external_id(
        pool,
        &db::users::CreateUser {
            id,
            username: username.to_string(),
            display_name: display_name.to_string(),
            email: email.map(String::from),
            password_hash: None,
            external_id: Some(external_id.to_string()),
            role: role.to_string(),
        },
        external_id,
    )
    .await?;

    // No row for this identity after a refused insert means the username or
    // email belongs to somebody else, which is a genuine conflict.
    match user {
        Some(user) => Ok(user.id),
        None => Err(ApiError::Conflict(format!(
            "cannot provision '{external_id}': its username or email is already taken by another user"
        ))),
    }
}

/// Sets the caller's picture from the image in the body: PNG, JPEG, GIF or
/// WebP, at most 1 MiB. Burst keeps it as a 256-pixel square PNG.
async fn set_avatar(
    auth: AuthUser,
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    body: bytes::Bytes,
) -> Result<Json<UserResponse>, ApiError> {
    if auth.api_key.is_some() {
        return Err(ApiError::BadRequest(
            "a bot's picture is set by an admin".into(),
        ));
    }
    let content_type = headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if !matches!(
        content_type,
        "image/png" | "image/jpeg" | "image/gif" | "image/webp"
    ) {
        return Err(ApiError::BadRequest(
            "the picture is sent as image/png, image/jpeg, image/gif or image/webp".into(),
        ));
    }
    let picture = crate::services::avatars::normalize(&body)?;
    let user = db::users::find_by_id(&state.db, auth.user_id)
        .await?
        .ok_or_else(|| ApiError::NotFound("User".into()))?;
    let previous = crate::services::avatars::uploaded_key(user.id, user.avatar_url.as_deref());

    let key = crate::services::avatars::storage_key(user.id, &picture.version);
    state
        .storage
        .put(&key, bytes::Bytes::from(picture.png), "image/png")
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    db::users::update_avatar(
        &state.db,
        user.id,
        &crate::services::avatars::url(user.id, &picture.version),
    )
    .await?;
    if let Some(previous) = previous.filter(|p| *p != key)
        && let Err(e) = state.storage.delete(&previous).await
    {
        tracing::warn!(user_id = %user.id, error = %e, "cannot delete a replaced picture");
    }

    let user = db::users::find_by_id(&state.db, auth.user_id)
        .await?
        .ok_or_else(|| ApiError::NotFound("User".into()))?;
    tracing::info!(user_id = %user.id, "picture set");
    Ok(Json(user_to_response(&user)))
}

/// Removes the picture the caller uploaded. With an identity provider, its
/// picture comes back at the next sign-in.
async fn remove_avatar(
    auth: AuthUser,
    State(state): State<AppState>,
) -> Result<Json<UserResponse>, ApiError> {
    let user = db::users::find_by_id(&state.db, auth.user_id)
        .await?
        .ok_or_else(|| ApiError::NotFound("User".into()))?;
    if let Some(key) = crate::services::avatars::uploaded_key(user.id, user.avatar_url.as_deref()) {
        db::users::clear_avatar(&state.db, user.id).await?;
        if let Err(e) = state.storage.delete(&key).await {
            tracing::warn!(user_id = %user.id, error = %e, "cannot delete a removed picture");
        }
    }
    let user = db::users::find_by_id(&state.db, auth.user_id)
        .await?
        .ok_or_else(|| ApiError::NotFound("User".into()))?;
    Ok(Json(user_to_response(&user)))
}

/// A user's uploaded picture, for any signed-in user. An `<img>` cannot send
/// a bearer header, so the token may come as the `access_token` parameter.
async fn get_avatar(
    _auth: QueryTokenAuthUser,
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> Result<axum::response::Response, ApiError> {
    use axum::http::header;
    use axum::response::IntoResponse;

    let not_found = || ApiError::NotFound("Picture".into());
    let id = burst_core::id::parse_prefixed_id(&user_id, "usr_").ok_or_else(not_found)?;
    let user = db::users::find_by_id(&state.db, id)
        .await?
        .ok_or_else(not_found)?;
    let key = crate::services::avatars::uploaded_key(user.id, user.avatar_url.as_deref())
        .ok_or_else(not_found)?;
    let (data, _) = state.storage.get(&key).await.map_err(|_| not_found())?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/png"),
            // The address names the picture's version: a new picture is a new address.
            (
                header::CACHE_CONTROL,
                "private, max-age=31536000, immutable",
            ),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; sandbox",
            ),
        ],
        data,
    )
        .into_response())
}
