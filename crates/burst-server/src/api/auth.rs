//! Sign-in with Burst's own accounts (ADR-015), and the documents a gateway
//! reads to verify the access tokens Burst signs.

use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;

use crate::AppState;
use crate::auth::local::{LocalAuth, Tokens};
use crate::error::ApiError;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/login", post(login))
        .route("/auth/refresh", post(refresh))
        .route("/auth/logout", post(logout))
}

/// Served at the root, where discovery looks for them.
pub fn well_known_router() -> Router<AppState> {
    Router::new()
        .route("/.well-known/openid-configuration", get(discovery))
        .route("/.well-known/jwks.json", get(jwks))
}

fn local(state: &AppState) -> Result<&Arc<LocalAuth>, ApiError> {
    state
        .local_auth
        .as_ref()
        .ok_or_else(|| ApiError::NotFound("Sign-in with a Burst account".into()))
}

/// The longest username or email address a sign-in takes, in characters.
const MAX_LOGIN_LENGTH: usize = 320;
/// The longest password a sign-in takes, in characters.
const MAX_PASSWORD_LENGTH: usize = 1024;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LoginRequest {
    /// A username, or an email address.
    username: String,
    password: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RefreshRequest {
    refresh_token: String,
}

/// Token responses are never stored (RFC 6749 §5.1).
fn no_store(tokens: Tokens) -> Response {
    (
        [(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))],
        Json(tokens),
    )
        .into_response()
}

async fn login(
    State(state): State<AppState>,
    Json(body): Json<LoginRequest>,
) -> Result<Response, ApiError> {
    // The same bounds as the spec's: the throttle keeps each username tried.
    let login_length = body.username.trim().chars().count();
    let password_length = body.password.chars().count();
    if !(1..=MAX_LOGIN_LENGTH).contains(&login_length)
        || !(1..=MAX_PASSWORD_LENGTH).contains(&password_length)
    {
        return Err(ApiError::BadRequest(format!(
            "a username has 1 to {MAX_LOGIN_LENGTH} characters and a password 1 to \
             {MAX_PASSWORD_LENGTH}"
        )));
    }
    let tokens = local(&state)?
        .sign_in(&state.db, &body.username, &body.password)
        .await?;
    Ok(no_store(tokens))
}

async fn refresh(
    State(state): State<AppState>,
    Json(body): Json<RefreshRequest>,
) -> Result<Response, ApiError> {
    let tokens = local(&state)?
        .refresh(&state.db, &body.refresh_token)
        .await?;
    Ok(no_store(tokens))
}

async fn logout(
    State(state): State<AppState>,
    Json(body): Json<RefreshRequest>,
) -> Result<StatusCode, ApiError> {
    local(&state)?
        .sign_out(&state.db, &body.refresh_token)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The discovery document of Burst's issuer. `jwks_uri` is built from the
/// address the request reached, so a gateway fetching it over an internal
/// address fetches the keys over that address too.
async fn discovery(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, ApiError> {
    let local = local(&state)?;
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .filter(|h| {
            !h.is_empty()
                && h.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'))
        })
        .ok_or_else(|| ApiError::BadRequest("a valid Host header is required".into()))?;
    let scheme = match headers
        .get("x-forwarded-proto")
        .and_then(|h| h.to_str().ok())
    {
        Some("https") => "https",
        _ => "http",
    };
    Ok(Json(serde_json::json!({
        "issuer": local.config().issuer,
        "jwks_uri": format!("{scheme}://{host}/.well-known/jwks.json"),
        "id_token_signing_alg_values_supported": ["ES256"],
    })))
}

async fn jwks(State(state): State<AppState>) -> Result<Json<serde_json::Value>, ApiError> {
    Ok(Json(local(&state)?.jwks()))
}
