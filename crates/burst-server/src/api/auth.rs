//! Sign-in with Burst's own accounts (ADR-015), and the documents a gateway
//! reads to verify the access tokens Burst signs.

use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::auth::local::{LocalAuth, Tokens};
use crate::error::ApiError;
use crate::services::local_accounts::{self, NewAccount};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/login", post(login))
        .route("/auth/refresh", post(refresh))
        .route("/auth/logout", post(logout))
        .route("/auth/bootstrap", get(bootstrap_status).post(bootstrap))
        .route("/auth/invitation", post(invitation))
        .route("/auth/register", post(register))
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

/// The cookie a browser keeps its refresh token in, out of reach of scripts.
/// The `__Host-` prefix makes browsers accept it only from this host, over
/// HTTPS, with `Path=/`: no sibling subdomain can set it.
pub const REFRESH_COOKIE: &str = "__Host-burst_refresh";
/// The cookie's name when it cannot be `Secure` (`auth.local.secure_cookie`
/// off), which the prefix requires. It goes only to the sign-in operations.
pub const PLAIN_REFRESH_COOKIE: &str = "burst_refresh";
const PLAIN_REFRESH_COOKIE_PATH: &str = "/api/auth";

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
    #[serde(default)]
    refresh_token_cookie: bool,
    /// The device token an earlier sign-in gave.
    #[serde(default)]
    device_token: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RefreshRequest {
    /// Absent when the refresh token is in the cookie.
    #[serde(default)]
    refresh_token: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BootstrapRequest {
    /// The configured setup token, or the one Burst logged at start.
    setup_token: String,
    username: String,
    password: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    refresh_token_cookie: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InvitationRequest {
    token: String,
}

/// What an invitation grants, shown before its account is created.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvitationSummary {
    pub role: String,
    pub expires_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegisterRequest {
    /// Absent for a registration without one, while registration is open.
    #[serde(default)]
    invitation_token: Option<String>,
    username: String,
    password: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    refresh_token_cookie: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapStatus {
    /// Whether the instance has no user yet, so the bootstrap can create its
    /// first admin.
    pub available: bool,
}

/// Where a client takes its refresh token: in the response body, or as the
/// HttpOnly cookie, which then never appears in a body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Delivery {
    Body,
    Cookie,
}

impl Delivery {
    fn asked(cookie: bool) -> Self {
        if cookie { Self::Cookie } else { Self::Body }
    }
}

/// The refresh cookie's name, path and `Secure` attribute.
fn cookie_shape(local: &LocalAuth) -> (&'static str, &'static str, &'static str) {
    if local.config().secure_cookie {
        (REFRESH_COOKIE, "/", "; Secure")
    } else {
        (PLAIN_REFRESH_COOKIE, PLAIN_REFRESH_COOKIE_PATH, "")
    }
}

/// The refresh token in the request's cookie, if any. Only the configured
/// name counts, so a cookie without the prefix is ignored.
fn refresh_cookie(local: &LocalAuth, headers: &HeaderMap) -> Option<String> {
    find_cookie(headers, cookie_shape(local).0)
}

fn find_cookie(headers: &HeaderMap, wanted: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == wanted)
        .map(|(_, value)| value.to_owned())
        .filter(|value| !value.is_empty())
}

/// The `Set-Cookie` value that stores `token` for `max_age` seconds, or with
/// `None` removes the cookie.
fn set_cookie(local: &LocalAuth, token: Option<(&str, u64)>) -> Result<HeaderValue, ApiError> {
    let (value, max_age) = token.unwrap_or(("", 0));
    let (name, path, secure) = cookie_shape(local);
    HeaderValue::from_str(&format!(
        "{name}={value}; Path={path}; Max-Age={max_age}; HttpOnly; SameSite=Strict{secure}"
    ))
    .map_err(|e| ApiError::Internal(format!("cannot build the refresh cookie: {e}")))
}

/// Token responses are never stored (RFC 6749 §5.1).
fn tokens_response(
    local: &LocalAuth,
    mut tokens: Tokens,
    delivery: Delivery,
    status: StatusCode,
) -> Result<Response, ApiError> {
    let mut headers = HeaderMap::new();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if delivery == Delivery::Cookie {
        let token = tokens
            .refresh_token
            .take()
            .ok_or_else(|| ApiError::Internal("no refresh token".into()))?;
        headers.insert(
            header::SET_COOKIE,
            set_cookie(local, Some((&token, tokens.refresh_token_expires_in)))?,
        );
    }
    Ok((status, headers, Json(tokens)).into_response())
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
    let local = local(&state)?;
    let tokens = local
        .sign_in(
            &state.db,
            &body.username,
            &body.password,
            body.device_token.as_deref(),
        )
        .await?;
    tokens_response(
        local,
        tokens,
        Delivery::asked(body.refresh_token_cookie),
        StatusCode::OK,
    )
}

/// Takes the refresh token from the body, or else from the cookie, and hands
/// the new one out the same way.
async fn refresh(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<RefreshRequest>,
) -> Result<Response, ApiError> {
    let local = local(&state)?;
    let (token, delivery) = match body.refresh_token {
        Some(token) => (token, Delivery::Body),
        None => (
            refresh_cookie(local, &headers).ok_or(ApiError::Unauthorized)?,
            Delivery::Cookie,
        ),
    };
    match local.refresh(&state.db, &token).await {
        Ok(tokens) => tokens_response(local, tokens, delivery, StatusCode::OK),
        // A cookie that no longer refreshes is removed.
        Err(ApiError::Unauthorized) if delivery == Delivery::Cookie => {
            let mut response = ApiError::Unauthorized.into_response();
            response
                .headers_mut()
                .insert(header::SET_COOKIE, set_cookie(local, None)?);
            Ok(response)
        }
        Err(err) => Err(err),
    }
}

/// Ends the session of the refresh token in the body or the cookie, and
/// removes the cookie. Succeeds whether or not a session was found.
async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<RefreshRequest>,
) -> Result<Response, ApiError> {
    let local = local(&state)?;
    if let Some(token) = body
        .refresh_token
        .or_else(|| refresh_cookie(local, &headers))
    {
        local.sign_out(&state.db, &token).await?;
    }
    Ok((
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, set_cookie(local, None)?)],
    )
        .into_response())
}

async fn bootstrap_status(
    State(state): State<AppState>,
) -> Result<Json<BootstrapStatus>, ApiError> {
    local(&state)?;
    let available = !crate::db::users::any_exist(&state.db).await?;
    Ok(Json(BootstrapStatus { available }))
}

/// Creates the instance's first user, an admin, and signs them in. Asks for
/// the setup token; refused once the instance has a user.
async fn bootstrap(
    State(state): State<AppState>,
    Json(body): Json<BootstrapRequest>,
) -> Result<Response, ApiError> {
    let local = local(&state)?;
    if !local.setup_token().matches(&body.setup_token) {
        tracing::warn!("first admin refused: the setup token does not match");
        return Err(ApiError::InvalidSetupToken);
    }
    let account = NewAccount::new(
        &body.username,
        body.display_name.as_deref(),
        body.email.as_deref(),
        &body.password,
    )?;
    let user = local_accounts::bootstrap(&state.db, account)
        .await?
        .ok_or_else(|| {
            ApiError::Conflict("the instance already has users: sign in instead".into())
        })?;
    tracing::info!(user_id = %user.id, username = %user.username, "first admin created");
    let tokens = local.start_session(&state.db, &user).await?;
    tokens_response(
        local,
        tokens,
        Delivery::asked(body.refresh_token_cookie),
        StatusCode::CREATED,
    )
}

/// What an invitation grants, while it can be used.
async fn invitation(
    State(state): State<AppState>,
    Json(body): Json<InvitationRequest>,
) -> Result<Json<InvitationSummary>, ApiError> {
    local(&state)?;
    let invitation = local_accounts::find_invitation(&state.db, &body.token).await?;
    Ok(Json(InvitationSummary {
        role: invitation.role,
        expires_at: burst_core::time::rfc3339(invitation.expires_at.to_jiff()),
    }))
}

/// Creates an account, with an invitation or while registration is open, and
/// signs it in.
async fn register(
    State(state): State<AppState>,
    Json(body): Json<RegisterRequest>,
) -> Result<Response, ApiError> {
    let local = local(&state)?;
    let account = NewAccount::new(
        &body.username,
        body.display_name.as_deref(),
        body.email.as_deref(),
        &body.password,
    )?;
    let user = local_accounts::register(
        &state.db,
        account,
        body.invitation_token.as_deref(),
        local.config().open_registration,
    )
    .await?;
    tracing::info!(user_id = %user.id, username = %user.username, role = %user.role, "account registered");
    let tokens = local.start_session(&state.db, &user).await?;
    tokens_response(
        local,
        tokens,
        Delivery::asked(body.refresh_token_cookie),
        StatusCode::CREATED,
    )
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

#[cfg(test)]
mod tests {
    use super::*;

    fn cookies(values: &[&str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for value in values {
            headers.append(header::COOKIE, HeaderValue::from_str(value).expect("value"));
        }
        headers
    }

    #[test]
    fn the_refresh_cookie_is_found_among_others() {
        for (values, found) in [
            (vec!["__Host-burst_refresh=burst_rt_1"], Some("burst_rt_1")),
            (
                vec!["theme=dark; __Host-burst_refresh=burst_rt_2; lang=en"],
                Some("burst_rt_2"),
            ),
            (
                vec!["theme=dark", "__Host-burst_refresh=burst_rt_3"],
                Some("burst_rt_3"),
            ),
            (vec!["burst_refresh=burst_rt_4"], None),
            (
                vec!["__Host-burst_refresh_old=x; x__Host-burst_refresh=y"],
                None,
            ),
            (vec!["__Host-burst_refresh="], None),
            (vec!["theme=dark"], None),
            (vec![], None),
        ] {
            assert_eq!(
                find_cookie(&cookies(&values), REFRESH_COOKIE).as_deref(),
                found,
                "{values:?}"
            );
        }
    }
}
