//! Who the caller is, in either authentication mode (ADR-014), and the Burst
//! user that identity maps to.
//!
//! The HTTP extractors and the WebSocket upgrade both go through
//! `authenticate`, so the two entry points cannot disagree.

pub mod api_key;
pub mod local;
pub mod oidc;
pub mod password;
pub mod throttle;

use std::net::IpAddr;

use axum::http::HeaderMap;
use serde_json::Value;

use crate::AppState;
use crate::api::trusted_peer;
use crate::config::{AuthConfig, AuthMode};
use crate::db;
use crate::error::ApiError;

/// An authenticated caller, before it is mapped to a Burst user.
#[derive(Debug, Clone)]
pub struct Identity {
    /// The identity provider's name for the caller: `sub`, as Barbacane's
    /// auth plugins also report it in `X-Auth-Consumer`.
    pub external_id: String,
    /// Profile claims (`name`, `email`, `picture`, `preferred_username`).
    pub claims: Option<Value>,
    /// `None` when the identity says nothing about groups.
    pub groups: Option<Vec<String>>,
    /// Set when Burst signed the token: the user and session it names. Such
    /// an identity maps to that user, whose role and profile Burst keeps.
    pub local: Option<local::LocalSubject>,
}

/// The authenticated user, and the API key or Burst session they used, if any.
pub struct Authenticated {
    pub user: db::users::UserRow,
    pub api_key: Option<uuid::Uuid>,
    pub session_id: Option<uuid::Uuid>,
}

/// Authenticates the caller: a Burst API key in either mode, otherwise the
/// identity the mode establishes, provisioned as a user.
pub async fn authenticate(
    state: &AppState,
    headers: &HeaderMap,
    peer: Option<IpAddr>,
    query_token: Option<&str>,
) -> Result<Authenticated, ApiError> {
    if let Some(token) = bearer_token(headers).or(query_token)
        && api_key::looks_like_key(token)
    {
        return key_holder(state, token).await;
    }
    let identity = identify(state, headers, peer, query_token).await?;
    let user = provision(state, &identity).await?;
    Ok(Authenticated {
        user,
        api_key: None,
        session_id: identity.local.map(|subject| subject.session_id),
    })
}

/// Whether a credential `authenticate` accepted for `user_id` still holds: the
/// user is not deactivated, the Burst session `session_id` is live, the API
/// key `api_key` is live. A WebSocket checks this while it stays open.
pub async fn still_holds(
    state: &AppState,
    user_id: uuid::Uuid,
    session_id: Option<uuid::Uuid>,
    api_key: Option<uuid::Uuid>,
) -> Result<bool, sqlx::Error> {
    let active = db::users::find_by_id(&state.db, user_id)
        .await?
        .is_some_and(|u| u.deactivated_at.is_none());
    if !active {
        return Ok(false);
    }
    if let Some(session) = session_id
        && !db::sessions::is_live(&state.db, session, user_id).await?
    {
        return Ok(false);
    }
    if let Some(key) = api_key
        && !db::api_keys::is_live(&state.db, key).await?
    {
        return Ok(false);
    }
    Ok(true)
}

/// The bot a live API key belongs to. A key holds in either mode and from any
/// peer: it is checked against Burst's own records, not a header a gateway
/// sets. A revoked or expired key, or one whose bot is deactivated, is refused.
async fn key_holder(state: &AppState, token: &str) -> Result<Authenticated, ApiError> {
    let key = db::api_keys::find_live_by_hash(&state.db, &api_key::hash(token))
        .await?
        .ok_or(ApiError::Unauthorized)?;
    let user = db::users::find_by_id(&state.db, key.user_id)
        .await?
        .filter(|u| u.is_bot && u.deactivated_at.is_none())
        .ok_or(ApiError::Unauthorized)?;
    if let Err(e) = db::api_keys::touch(&state.db, key.id).await {
        tracing::warn!(key_id = %key.id, error = %e, "failed to record an API key's use");
    }
    Ok(Authenticated {
        user,
        api_key: Some(key.id),
        session_id: None,
    })
}

/// Establishes the caller's identity.
///
/// In `trusted-headers` mode it comes from the `X-Auth-*` headers, believed
/// only from a peer in `trusted_proxies`. In `oidc` mode it comes from a
/// verified bearer token, read from `Authorization` or, for the WebSocket
/// upgrade, from `access_token` (RFC 6750 §2.3); the `X-Auth-*` headers are
/// ignored.
pub async fn identify(
    state: &AppState,
    headers: &HeaderMap,
    peer: Option<IpAddr>,
    query_token: Option<&str>,
) -> Result<Identity, ApiError> {
    match state.config.auth.mode {
        AuthMode::TrustedHeaders => {
            let trusted = peer
                .is_some_and(|ip| trusted_peer::is_trusted(ip, &state.config.auth.trusted_proxies));
            if !trusted {
                return Err(ApiError::Unauthorized);
            }
            let mut identity = identity_from_headers(headers).ok_or(ApiError::Unauthorized)?;
            if let Some(local) = &state.local_auth
                && let Some(claims) = &identity.claims
            {
                identity.local = local.subject_from_claims(claims);
            }
            Ok(identity)
        }
        AuthMode::Oidc => {
            let token = bearer_token(headers)
                .or(query_token)
                .ok_or(ApiError::Unauthorized)?;
            if let Some(local) = &state.local_auth
                && let Some(verified) = local.verify(token)
            {
                let subject = verified?;
                return Ok(Identity {
                    external_id: burst_core::id::format_user_id(subject.user_id),
                    claims: None,
                    groups: None,
                    local: Some(subject),
                });
            }
            let Some(verifier) = state.oidc.as_ref() else {
                tracing::debug!(
                    "bearer token refused: Burst did not sign it, and no identity provider is configured"
                );
                return Err(ApiError::Unauthorized);
            };
            let claims = verifier.verify(token).await.map_err(|e| match e {
                oidc::VerifyError::Unavailable(reason) => {
                    ApiError::Internal(format!("cannot verify tokens: {reason}"))
                }
                rejected => {
                    tracing::debug!(reason = %rejected, "bearer token refused");
                    ApiError::Unauthorized
                }
            })?;
            let config = verifier.config();
            Ok(identity_from_claims(
                claims,
                config.groups_claim.as_deref(),
                config.groups_claim_separator.as_deref(),
            ))
        }
    }
}

/// The token of an `Authorization: Bearer` header.
fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let value = headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?;
    let (scheme, token) = value.split_once(' ')?;
    let token = token.trim();
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then_some(token)
}

fn identity_from_headers(headers: &HeaderMap) -> Option<Identity> {
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    let external_id = header("x-auth-consumer")?.to_string();
    let claims = header("x-auth-claims").and_then(|c| serde_json::from_str(c).ok());
    let groups = header("x-auth-consumer-groups").map(|g| {
        g.split(',')
            .map(str::trim)
            .filter(|g| !g.is_empty())
            .map(str::to_string)
            .collect()
    });
    Some(Identity {
        external_id,
        claims,
        groups,
        local: None,
    })
}

fn identity_from_claims(
    claims: Value,
    groups_claim: Option<&str>,
    separator: Option<&str>,
) -> Identity {
    let groups = oidc::groups_from_claims(&claims, groups_claim, separator);
    let external_id = claims
        .get("sub")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    Identity {
        external_id,
        claims: Some(claims),
        groups,
        local: None,
    }
}

/// The Burst user for `identity`: created on first sight (JIT provisioning,
/// ADR-006), and otherwise brought in line with the identity's profile claims
/// and groups.
pub async fn provision(
    state: &AppState,
    identity: &Identity,
) -> Result<db::users::UserRow, ApiError> {
    if let Some(subject) = identity.local {
        return local_user(state, subject).await;
    }
    if !holds_a_required_group(
        &state.config.auth.required_groups,
        identity.groups.as_deref(),
    ) {
        tracing::info!(
            external_id = %identity.external_id,
            "identity refused: it holds none of the required groups"
        );
        return Err(ApiError::NotInRequiredGroup);
    }
    let user = provision_user(state, identity).await?;
    // Group bindings follow the groups the identity carries (ADR-017). A
    // failure here leaves memberships as they were; it does not refuse the
    // sign-in.
    if let Some(groups) = &identity.groups
        && let Err(e) = crate::services::group_bindings::sync_user(state, &user, groups).await
    {
        tracing::warn!(user_id = %user.id, error = %e, "failed to apply group bindings");
    }
    Ok(user)
}

/// The user a token Burst signed names, while its session lasts and the user
/// can sign in.
async fn local_user(
    state: &AppState,
    subject: local::LocalSubject,
) -> Result<db::users::UserRow, ApiError> {
    let user = db::users::find_by_id(&state.db, subject.user_id)
        .await?
        .filter(|u| !u.is_bot && u.deactivated_at.is_none())
        .ok_or(ApiError::Unauthorized)?;
    if !db::sessions::is_live(&state.db, subject.session_id, user.id).await? {
        return Err(ApiError::Unauthorized);
    }
    Ok(user)
}

async fn provision_user(
    state: &AppState,
    identity: &Identity,
) -> Result<db::users::UserRow, ApiError> {
    let pool = &state.db;
    let external_id = identity.external_id.as_str();
    let claims = identity.claims.as_ref();
    let role = role_from_groups(&state.config.auth, identity.groups.as_deref());

    if let Some(user) = db::users::find_by_external_id(pool, external_id).await? {
        // An identity without claims (an API key) leaves the stored profile and
        // role as they are.
        if let Some(claims) = claims
            && sync_profile(pool, &user, claims, role.as_deref()).await
            && let Some(updated) = db::users::find_by_external_id(pool, external_id).await?
        {
            return Ok(updated);
        }
        return Ok(user);
    }

    let display_name = claims
        .and_then(display_name)
        .unwrap_or_else(|| humanize_username(external_id));
    let username = claims
        .and_then(|c| claim_string(c, "preferred_username"))
        .unwrap_or_else(|| external_id.to_string());
    let email = claims.and_then(|c| claim_string(c, "email"));
    crate::api::users::jit_provision(
        pool,
        external_id,
        &username,
        &display_name,
        email.as_deref(),
        role.as_deref().unwrap_or("member"),
    )
    .await?;

    let user = db::users::find_by_external_id(pool, external_id)
        .await?
        .ok_or(ApiError::Unauthorized)?;
    if let Some(picture) = claims.and_then(|c| claim_string(c, "picture")) {
        if let Err(e) = db::users::update_avatar(pool, user.id, &picture).await {
            tracing::warn!(user_id = %user.id, error = %e, "failed to set avatar from claims");
        }
        return db::users::find_by_external_id(pool, external_id)
            .await?
            .ok_or(ApiError::Unauthorized);
    }
    Ok(user)
}

/// Writes the profile fields the claims change, and returns whether anything
/// was written. The identity provider is authoritative for the role where it
/// says anything; where it says nothing, the stored role stands, so a role an
/// admin set by hand survives.
async fn sync_profile(
    pool: &sqlx::PgPool,
    user: &db::users::UserRow,
    claims: &Value,
    role: Option<&str>,
) -> bool {
    let mut written = false;
    let new_name = display_name(claims);
    let new_email = claim_string(claims, "email");
    // A picture the user uploaded stays: the identity provider's does not
    // replace it.
    let new_avatar = claim_string(claims, "picture")
        .filter(|_| !crate::services::avatars::is_uploaded(user.avatar_url.as_deref()));
    let new_username = claim_string(claims, "preferred_username");

    let changed = new_name.as_ref().is_some_and(|n| n != &user.display_name)
        || (new_email.is_some() && new_email != user.email)
        || (new_avatar.is_some() && new_avatar != user.avatar_url)
        || new_username.as_ref().is_some_and(|u| u != &user.username);
    if changed {
        match db::users::sync_profile(
            pool,
            user.id,
            new_name.as_deref(),
            new_email.as_deref(),
            new_avatar.as_deref(),
            new_username.as_deref(),
        )
        .await
        {
            Ok(_) => written = true,
            Err(e) => {
                tracing::warn!(user_id = %user.id, error = %e, "failed to sync profile from claims")
            }
        }
    }

    if let Some(role) = role
        && role != user.role
    {
        match db::users::update_role(pool, user.id, role).await {
            Ok(_) => written = true,
            Err(e) => {
                tracing::warn!(user_id = %user.id, error = %e, "failed to sync role from groups")
            }
        }
    }
    written
}

/// Whether `groups` holds one of `required`. An empty `required` admits every
/// identity; an identity that says nothing about groups holds none.
fn holds_a_required_group(required: &[String], groups: Option<&[String]>) -> bool {
    required.is_empty() || groups.is_some_and(|groups| groups.iter().any(|g| required.contains(g)))
}

/// The role `groups` imply under `auth.admin_groups` and
/// `auth.integrator_groups`, or `None` when the identity says nothing about
/// groups. Absent groups are not "no groups": reading them as `member` would
/// demote every user whose identity carries none, including one an admin has
/// just promoted by hand.
fn role_from_groups(auth: &AuthConfig, groups: Option<&[String]>) -> Option<String> {
    let groups = groups?;
    let holds = |names: &[String]| groups.iter().any(|g| names.contains(g));
    Some(
        if holds(&auth.admin_groups) {
            "admin"
        } else if holds(&auth.integrator_groups) {
            "integrator"
        } else {
            "member"
        }
        .to_string(),
    )
}

fn claim_string(claims: &Value, key: &str) -> Option<String> {
    claims.get(key).and_then(Value::as_str).map(String::from)
}

/// `name`, else `given_name` with `family_name`, else `preferred_username`.
fn display_name(claims: &Value) -> Option<String> {
    if let Some(name) = claim_string(claims, "name") {
        return Some(name);
    }
    let given = claim_string(claims, "given_name");
    let family = claim_string(claims, "family_name");
    match (given, family) {
        (Some(g), Some(f)) => Some(format!("{g} {f}")),
        (Some(g), None) => Some(g),
        _ => claim_string(claims, "preferred_username"),
    }
}

/// "alice" becomes "Alice".
fn humanize_username(username: &str) -> String {
    let mut chars = username.chars();
    match chars.next() {
        None => String::new(),
        Some(c) => c.to_uppercase().to_string() + chars.as_str(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.insert(
                axum::http::HeaderName::from_bytes(name.as_bytes()).expect("name"),
                value.parse().expect("value"),
            );
        }
        map
    }

    fn groups(header: Option<&str>) -> Option<Vec<String>> {
        let mut pairs = vec![("x-auth-consumer", "alice")];
        if let Some(g) = header {
            pairs.push(("x-auth-consumer-groups", g));
        }
        identity_from_headers(&headers(&pairs))
            .expect("identity")
            .groups
    }

    fn role(header: Option<&str>) -> Option<String> {
        role_from_groups(&AuthConfig::default(), groups(header).as_deref())
    }

    #[test]
    fn display_name_prefers_name_then_given_and_family_then_username() {
        assert_eq!(
            display_name(&json!({"name": "Alice Smith", "preferred_username": "alice"})),
            Some("Alice Smith".into())
        );
        assert_eq!(
            display_name(&json!({"given_name": "Alice", "family_name": "Smith"})),
            Some("Alice Smith".into())
        );
        assert_eq!(
            display_name(&json!({"preferred_username": "alice"})),
            Some("alice".into())
        );
        assert_eq!(display_name(&json!({"sub": "abc"})), None);
    }

    #[test]
    fn humanize_username_capitalizes() {
        assert_eq!(humanize_username("alice"), "Alice");
        assert_eq!(humanize_username(""), "");
    }

    #[test]
    fn admin_outranks_integrator_and_anything_else_is_member() {
        assert_eq!(role(Some("admin")).as_deref(), Some("admin"));
        assert_eq!(
            role(Some("member, admin, moderator")).as_deref(),
            Some("admin")
        );
        assert_eq!(role(Some("integrator")).as_deref(), Some("integrator"));
        assert_eq!(role(Some("integrator, admin")).as_deref(), Some("admin"));
        assert_eq!(role(Some("user, editor")).as_deref(), Some("member"));
    }

    /// The auth plugins omit the header for an identity with no groups, and a
    /// deployment may not map groups at all. Reading that as `member` would
    /// demote a user an admin has just promoted by hand.
    #[test]
    fn the_role_groups_name_the_groups_that_give_each_role() {
        let auth = AuthConfig {
            admin_groups: vec!["chat-admins".into(), "ops".into()],
            integrator_groups: vec!["chat-bots".into()],
            ..AuthConfig::default()
        };
        let role = |header: &str| role_from_groups(&auth, groups(Some(header)).as_deref());
        assert_eq!(role("dev, ops").as_deref(), Some("admin"));
        assert_eq!(role("chat-bots").as_deref(), Some("integrator"));
        assert_eq!(role("chat-bots, chat-admins").as_deref(), Some("admin"));
        // The role names themselves give nothing once other groups are named.
        assert_eq!(role("admin, integrator").as_deref(), Some("member"));
    }

    #[test]
    fn an_absent_groups_header_says_nothing_about_the_role() {
        assert_eq!(role(None), None);
    }

    #[test]
    fn a_required_group_admits_only_identities_holding_one() {
        let required = vec!["chat-users".to_string(), "chat-admins".to_string()];
        let holds =
            |header: Option<&str>| holds_a_required_group(&required, groups(header).as_deref());
        assert!(holds(Some("dev, chat-admins")));
        assert!(!holds(Some("dev")));
        assert!(!holds(Some("")));
        // Saying nothing about groups is holding none of them.
        assert!(!holds(None));
        // Group names compare exactly.
        assert!(!holds(Some("Chat-Users")));
    }

    #[test]
    fn no_required_group_admits_every_identity() {
        assert!(holds_a_required_group(&[], None));
        assert!(holds_a_required_group(&[], groups(Some("dev")).as_deref()));
    }

    /// An empty value is a statement, unlike an absent header: the identity was
    /// asked about its groups and has none.
    #[test]
    fn an_empty_groups_header_means_member() {
        assert_eq!(role(Some("")).as_deref(), Some("member"));
    }

    #[test]
    fn the_headers_give_the_consumer_and_its_claims() {
        let identity = identity_from_headers(&headers(&[
            ("x-auth-consumer", "user-123"),
            ("x-auth-claims", r#"{"email":"alice@example.com"}"#),
        ]))
        .expect("identity");
        assert_eq!(identity.external_id, "user-123");
        assert_eq!(
            identity.claims.and_then(|c| claim_string(&c, "email")),
            Some("alice@example.com".into())
        );
        assert!(identity_from_headers(&headers(&[])).is_none());
    }

    #[test]
    fn a_token_gives_the_subject_and_the_configured_groups() {
        let identity = identity_from_claims(
            json!({"sub": "user-123", "roles": ["integrator"]}),
            Some("roles"),
            None,
        );
        assert_eq!(identity.external_id, "user-123");
        assert_eq!(identity.groups, Some(vec!["integrator".to_string()]));
        assert_eq!(
            role_from_groups(&AuthConfig::default(), identity.groups.as_deref()).as_deref(),
            Some("integrator")
        );
    }

    #[test]
    fn only_a_bearer_authorization_header_carries_a_token() {
        assert_eq!(
            bearer_token(&headers(&[("authorization", "Bearer abc.def.ghi")])),
            Some("abc.def.ghi")
        );
        assert_eq!(
            bearer_token(&headers(&[("authorization", "bearer abc")])),
            Some("abc")
        );
        assert_eq!(
            bearer_token(&headers(&[("authorization", "Basic abc")])),
            None
        );
        assert_eq!(
            bearer_token(&headers(&[("authorization", "Bearer ")])),
            None
        );
        assert_eq!(bearer_token(&headers(&[])), None);
    }
}
