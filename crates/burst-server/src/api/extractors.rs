use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use uuid::Uuid;

use crate::AppState;
use crate::auth;
use crate::db::audit_log::Actor;
use crate::error::ApiError;

/// The authenticated caller, as a Burst user: a bot holding an API key, or an
/// identity from a verified bearer token or trusted gateway headers, depending
/// on the authentication mode; a first-time caller is provisioned (ADR-006).
pub struct AuthUser {
    pub user_id: Uuid,
    pub user_role: String,
    /// The API key the caller authenticated with, if any.
    pub api_key: Option<Uuid>,
    /// The Burst session the caller's access token belongs to, if any.
    pub session_id: Option<Uuid>,
}

impl AuthUser {
    /// Who the audit log records for an action this caller takes.
    pub fn actor(&self) -> Actor {
        Actor {
            user_id: self.user_id,
            api_key: self.api_key,
        }
    }
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        authenticate(parts, state, None).await
    }
}

/// `AuthUser` for a route an element without headers loads (an `<img>`, a
/// download link): in `oidc` mode the token may also come as `?access_token=`
/// (RFC 6750 §2.3). The spec allows the same on the same operations at the
/// gateway. Every other route takes the header only, since a token in a URL
/// ends up in logs and browser history.
pub struct QueryTokenAuthUser(pub AuthUser);

impl FromRequestParts<AppState> for QueryTokenAuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        #[derive(serde::Deserialize)]
        struct TokenQuery {
            access_token: Option<String>,
        }
        let token = axum::extract::Query::<TokenQuery>::try_from_uri(&parts.uri)
            .ok()
            .and_then(|q| q.0.access_token);
        authenticate(parts, state, token.as_deref())
            .await
            .map(QueryTokenAuthUser)
    }
}

async fn authenticate(
    parts: &Parts,
    state: &AppState,
    query_token: Option<&str>,
) -> Result<AuthUser, ApiError> {
    let peer = parts
        .extensions
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .map(|info| info.0.ip());
    let caller = auth::authenticate(state, &parts.headers, peer, query_token).await?;
    Ok(AuthUser {
        user_id: caller.user.id,
        user_role: caller.user.role,
        api_key: caller.api_key,
        session_id: caller.session_id,
    })
}

/// Extracts an authenticated admin user. Rejects non-admin roles with 403.
pub struct AdminUser {
    pub user_id: Uuid,
    pub api_key: Option<Uuid>,
}

impl AdminUser {
    /// Who the audit log records for an action this admin takes.
    pub fn actor(&self) -> Actor {
        Actor {
            user_id: self.user_id,
            api_key: self.api_key,
        }
    }
}

impl FromRequestParts<AppState> for AdminUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let auth = AuthUser::from_request_parts(parts, state).await?;
        if auth.user_role != "admin" {
            return Err(ApiError::Forbidden);
        }
        Ok(AdminUser {
            user_id: auth.user_id,
            api_key: auth.api_key,
        })
    }
}

/// Extracts an authenticated user with integration management privileges.
/// Accepts users with `admin` or `integrator` roles. Rejects others with 403.
pub struct IntegrationUser {
    pub user_id: Uuid,
    /// An admin manages integrations on any channel; an integrator only on
    /// channels they belong to.
    pub is_admin: bool,
    pub api_key: Option<Uuid>,
}

impl IntegrationUser {
    /// Who the audit log records for an action this caller takes.
    pub fn actor(&self) -> Actor {
        Actor {
            user_id: self.user_id,
            api_key: self.api_key,
        }
    }
}

impl FromRequestParts<AppState> for IntegrationUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let auth = AuthUser::from_request_parts(parts, state).await?;
        if auth.user_role != "admin" && auth.user_role != "integrator" {
            return Err(ApiError::Forbidden);
        }
        Ok(IntegrationUser {
            user_id: auth.user_id,
            is_admin: auth.user_role == "admin",
            api_key: auth.api_key,
        })
    }
}

/// Pagination query parameters.
#[derive(Debug, serde::Deserialize)]
pub struct PaginationParams {
    pub cursor: Option<String>,
    /// Read from a number or its text: a struct that flattens these parameters
    /// hands each value over as text.
    #[serde(default = "default_limit", deserialize_with = "number_or_text")]
    pub limit: i64,
}

fn default_limit() -> i64 {
    50
}

fn number_or_text<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
    struct NumberOrText;

    impl serde::de::Visitor<'_> for NumberOrText {
        type Value = i64;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("an integer")
        }

        fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<i64, E> {
            Ok(v)
        }

        fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<i64, E> {
            i64::try_from(v).map_err(E::custom)
        }

        fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<i64, E> {
            v.parse().map_err(E::custom)
        }
    }

    deserializer.deserialize_any(NumberOrText)
}

impl PaginationParams {
    pub fn clamped_limit(&self) -> i64 {
        self.limit.clamp(1, 200)
    }

    /// Parse the cursor string into a UUID, stripping any known prefix
    /// (e.g. `msg_`, `ch_`, `usr_`, `att_`).
    pub fn cursor_uuid(&self) -> Option<Uuid> {
        self.cursor.as_deref().and_then(|s| {
            // Try stripping known prefixes, fall back to raw UUID parse
            for prefix in &["msg_", "ch_", "usr_", "att_", "wh_"] {
                if let Some(rest) = s.strip_prefix(prefix) {
                    return Uuid::parse_str(rest).ok();
                }
            }
            Uuid::parse_str(s).ok()
        })
    }
}
