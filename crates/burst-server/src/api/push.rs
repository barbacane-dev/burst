//! Web push subscriptions (ADR-019).

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get};
use axum::{Json, Router};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use burst_core::time::rfc3339;
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::api::PaginatedResponse;
use crate::api::extractors::AuthUser;
use crate::db;
use crate::error::ApiError;
use crate::push::encrypt::{AUTH_SECRET_LEN, PUBLIC_KEY_LEN};
use crate::push::{Push, endpoint};

/// The longest device name stored.
const MAX_DEVICE_CHARS: usize = 100;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/push/key", get(get_key))
        .route(
            "/users/me/push-subscriptions",
            get(list_subscriptions).post(subscribe),
        )
        .route(
            "/users/me/push-subscriptions/{subscription_id}",
            delete(unsubscribe),
        )
}

fn push(state: &AppState) -> Result<&Arc<Push>, ApiError> {
    state
        .push
        .as_ref()
        .ok_or_else(|| ApiError::NotFound("Web push".into()))
}

/// Bots have no browser to notify.
fn refuse_bots(auth: &AuthUser) -> Result<(), ApiError> {
    if auth.api_key.is_some() {
        return Err(ApiError::BadRequest(
            "bots do not receive push notifications".into(),
        ));
    }
    Ok(())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PushKeyResponse {
    pub public_key: String,
}

/// The key browsers subscribe with.
async fn get_key(
    _auth: AuthUser,
    State(state): State<AppState>,
) -> Result<Json<PushKeyResponse>, ApiError> {
    Ok(Json(PushKeyResponse {
        public_key: push(&state)?.public_key().to_string(),
    }))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PushSubscriptionResponse {
    pub id: String,
    pub device: String,
    pub created_at: String,
}

fn subscription_response(row: db::push_subscriptions::SubscriptionRow) -> PushSubscriptionResponse {
    PushSubscriptionResponse {
        id: burst_core::id::format_push_subscription_id(row.id),
        device: row.device,
        created_at: rfc3339(row.created_at),
    }
}

/// The caller's browsers that receive pushes. Endpoints are capability URLs
/// and are never returned.
async fn list_subscriptions(
    auth: AuthUser,
    State(state): State<AppState>,
) -> Result<Json<PaginatedResponse<PushSubscriptionResponse>>, ApiError> {
    push(&state)?;
    let items = db::push_subscriptions::list_for_user(&state.db, auth.user_id)
        .await?
        .into_iter()
        .map(subscription_response)
        .collect();
    Ok(Json(PaginatedResponse {
        items,
        cursor: None,
    }))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscribeRequest {
    endpoint: String,
    keys: SubscriptionKeys,
    device: String,
    origin: String,
}

#[derive(Debug, Deserialize)]
pub struct SubscriptionKeys {
    p256dh: String,
    auth: String,
}

fn key(value: &str, len: usize, name: &str) -> Result<Vec<u8>, ApiError> {
    URL_SAFE_NO_PAD
        .decode(value.trim_end_matches('='))
        .ok()
        .filter(|bytes| bytes.len() == len)
        .ok_or_else(|| ApiError::BadRequest(format!("keys.{name} is not {len} bytes in base64url")))
}

/// Subscribes the caller's browser. Made with a Burst session, the
/// subscription ends with it.
async fn subscribe(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(body): Json<SubscribeRequest>,
) -> Result<(StatusCode, Json<PushSubscriptionResponse>), ApiError> {
    let push = push(&state)?;
    refuse_bots(&auth)?;
    if endpoint::permitted(&body.endpoint, &push.config().endpoint_hosts).is_none() {
        return Err(ApiError::BadRequest(
            "the endpoint is not an HTTPS address of a push service this instance sends to".into(),
        ));
    }
    let p256dh = key(&body.keys.p256dh, PUBLIC_KEY_LEN, "p256dh")?;
    if !crate::push::encrypt::is_public_key(&p256dh) {
        return Err(ApiError::BadRequest(
            "keys.p256dh is not an uncompressed P-256 point".into(),
        ));
    }
    let auth_secret = key(&body.keys.auth, AUTH_SECRET_LEN, "auth")?;
    let origin = endpoint::instance_origin(&body.origin).ok_or_else(|| {
        ApiError::BadRequest("origin is not an https origin, or http to localhost".into())
    })?;
    let device = body.device.trim();
    if device.is_empty() || device.chars().count() > MAX_DEVICE_CHARS {
        return Err(ApiError::BadRequest(format!(
            "device must have 1 to {MAX_DEVICE_CHARS} characters"
        )));
    }
    let upserted = db::push_subscriptions::upsert(
        &state.db,
        db::push_subscriptions::NewSubscription {
            user_id: auth.user_id,
            session_id: auth.session_id,
            endpoint: &body.endpoint,
            p256dh: &p256dh,
            auth: &auth_secret,
            origin: &origin,
            device,
        },
    )
    .await?;
    if upserted.created {
        tracing::info!(user_id = %auth.user_id, subscription_id = %upserted.row.id, "push subscription added");
    }
    Ok((
        StatusCode::CREATED,
        Json(subscription_response(upserted.row)),
    ))
}

/// Ends one of the caller's subscriptions.
async fn unsubscribe(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(subscription_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    push(&state)?;
    let not_found = || ApiError::NotFound("Push subscription".into());
    let id = burst_core::id::parse_prefixed_id(&subscription_id, "psub_").ok_or_else(not_found)?;
    if !db::push_subscriptions::delete_for_user(&state.db, auth.user_id, id).await? {
        return Err(not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}
