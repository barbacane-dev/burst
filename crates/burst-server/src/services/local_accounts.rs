//! Creating local accounts (ADR-015): the rules every new account meets, the
//! first-run bootstrap, and the admins an operator creates.

use sqlx::PgPool;

use crate::auth::password;
use crate::db;
use crate::error::ApiError;

const MAX_USERNAME_LENGTH: usize = 64;
const MAX_DISPLAY_NAME_LENGTH: usize = 128;
const MAX_EMAIL_LENGTH: usize = 320;

/// A local account that meets the rules, not yet created.
#[derive(Debug, Clone)]
pub struct NewAccount {
    pub username: String,
    pub display_name: String,
    pub email: Option<String>,
    password: String,
}

/// Who asked for an account, for the audit log.
#[derive(Debug, Clone, Copy)]
pub enum Origin {
    /// The first-run bootstrap endpoint.
    Bootstrap,
    /// `burst admin create`.
    Cli,
}

impl Origin {
    fn as_str(self) -> &'static str {
        match self {
            Origin::Bootstrap => "bootstrap",
            Origin::Cli => "cli",
        }
    }
}

impl NewAccount {
    /// Checks an account against the rules: a username of 1 to 64 lowercase
    /// letters, digits, `_` or `-`, as bot usernames; a display name of up to
    /// 128 characters, the username when absent; an optional email address;
    /// and a password `password::check_new` accepts.
    pub fn new(
        username: &str,
        display_name: Option<&str>,
        email: Option<&str>,
        password: &str,
    ) -> Result<Self, ApiError> {
        if username.is_empty() || username.chars().count() > MAX_USERNAME_LENGTH {
            return Err(ApiError::BadRequest(format!(
                "a username has 1 to {MAX_USERNAME_LENGTH} characters"
            )));
        }
        if !username
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
        {
            return Err(ApiError::BadRequest(
                "a username has only lowercase letters, digits, underscores and hyphens".into(),
            ));
        }
        let display_name = display_name.map(str::trim).unwrap_or(username);
        if display_name.is_empty()
            || display_name.chars().count() > MAX_DISPLAY_NAME_LENGTH
            || display_name.chars().any(char::is_control)
        {
            return Err(ApiError::BadRequest(format!(
                "a display name has 1 to {MAX_DISPLAY_NAME_LENGTH} characters and no control \
                 characters"
            )));
        }
        let email = email.map(str::trim).filter(|e| !e.is_empty());
        if let Some(email) = email {
            let shaped = email.chars().count() <= MAX_EMAIL_LENGTH
                && !email.chars().any(char::is_whitespace)
                && email
                    .split_once('@')
                    .is_some_and(|(local, domain)| !local.is_empty() && domain.contains('.'));
            if !shaped {
                return Err(ApiError::BadRequest(format!(
                    "'{email}' is not an email address"
                )));
            }
        }
        password::check_new(password).map_err(ApiError::BadRequest)?;
        Ok(Self {
            username: username.to_string(),
            display_name: display_name.to_string(),
            email: email.map(str::to_string),
            password: password.to_string(),
        })
    }

    async fn into_row(self) -> Result<db::users::CreateUser, ApiError> {
        let hash = hash(self.password).await?;
        Ok(db::users::CreateUser {
            id: burst_core::id::new_id(),
            username: self.username,
            display_name: self.display_name,
            email: self.email,
            password_hash: Some(hash),
            external_id: None,
            role: "admin".into(),
        })
    }
}

/// Creates the instance's first user, an admin. `None` when the instance
/// already has a user: the bootstrap is over.
pub async fn bootstrap(
    pool: &PgPool,
    account: NewAccount,
) -> Result<Option<db::users::UserRow>, ApiError> {
    if db::users::any_exist(pool).await? {
        return Ok(None);
    }
    let row = account.into_row().await?;
    let Some(user) = db::users::create_first(pool, &row).await? else {
        return Ok(None);
    };
    record(pool, &user, Origin::Bootstrap).await;
    Ok(Some(user))
}

/// Creates an admin with a password, whether or not the instance has users.
pub async fn create_admin(
    pool: &PgPool,
    account: NewAccount,
    origin: Origin,
) -> Result<db::users::UserRow, ApiError> {
    if db::users::find_by_username(pool, &account.username)
        .await?
        .is_some()
    {
        return Err(ApiError::Conflict(format!(
            "the username '{}' is taken",
            account.username
        )));
    }
    if let Some(email) = &account.email
        && db::users::find_by_email(pool, email).await?.is_some()
    {
        return Err(ApiError::Conflict(format!(
            "the email address '{email}' is taken"
        )));
    }
    let row = account.into_row().await?;
    let user = db::users::create(pool, &row).await?;
    record(pool, &user, origin).await;
    Ok(user)
}

/// The Argon2id hash of `password`, computed off the async runtime.
async fn hash(password: String) -> Result<String, ApiError> {
    tokio::task::spawn_blocking(move || password::hash(&password))
        .await
        .map_err(|e| ApiError::Internal(format!("password hashing failed: {e}")))?
        .map_err(ApiError::Internal)
}

/// Gives a person a new password, as an admin, and ends their sessions. Bots
/// sign in with API keys, and an account an identity provider provisioned
/// signs in there, so neither takes a password.
pub async fn reset_password(
    pool: &PgPool,
    user: &db::users::UserRow,
    password: &str,
    actor: db::audit_log::Actor,
) -> Result<(), ApiError> {
    if user.is_bot {
        return Err(ApiError::BadRequest(
            "a bot signs in with API keys, not a password".into(),
        ));
    }
    if user.external_id.is_some() {
        return Err(ApiError::Conflict(
            "the account signs in through its identity provider".into(),
        ));
    }
    password::check_new(password).map_err(ApiError::BadRequest)?;
    let hash = hash(password.to_owned()).await?;
    db::users::set_password(pool, user.id, &hash).await?;
    db::audit_log::insert(
        pool,
        burst_core::id::new_id(),
        actor,
        "user.password_reset",
        "user",
        user.id,
        None,
    )
    .await?;
    Ok(())
}

async fn record(pool: &PgPool, user: &db::users::UserRow, origin: Origin) {
    let entry = db::audit_log::insert(
        pool,
        burst_core::id::new_id(),
        db::audit_log::Actor {
            user_id: user.id,
            api_key: None,
        },
        "user.created",
        "user",
        user.id,
        Some(serde_json::json!({ "role": user.role, "via": origin.as_str() })),
    )
    .await;
    if let Err(e) = entry {
        tracing::warn!(user_id = %user.id, error = %e, "failed to record a new account");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWORD: &str = "correct horse battery";

    #[test]
    fn a_username_follows_the_bot_username_rules() {
        assert!(NewAccount::new("alice-2_b", None, None, PASSWORD).is_ok());
        for bad in ["", "Alice", "alice smith", "alicé", &"a".repeat(65)] {
            assert!(
                NewAccount::new(bad, None, None, PASSWORD).is_err(),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn the_display_name_defaults_to_the_username_and_is_trimmed() {
        let account = NewAccount::new("alice", None, None, PASSWORD).expect("valid");
        assert_eq!(account.display_name, "alice");
        let account =
            NewAccount::new("alice", Some("  Alice Liddell "), None, PASSWORD).expect("valid");
        assert_eq!(account.display_name, "Alice Liddell");
        assert!(NewAccount::new("alice", Some("   "), None, PASSWORD).is_err());
        assert!(NewAccount::new("alice", Some("a\u{7}b"), None, PASSWORD).is_err());
    }

    #[test]
    fn an_email_address_is_optional_but_shaped_like_one() {
        let account = NewAccount::new("alice", None, Some(" "), PASSWORD).expect("valid");
        assert_eq!(account.email, None);
        let account =
            NewAccount::new("alice", None, Some("alice@example.org"), PASSWORD).expect("valid");
        assert_eq!(account.email.as_deref(), Some("alice@example.org"));
        for bad in [
            "alice",
            "@example.org",
            "alice@localhost",
            "a lice@example.org",
        ] {
            assert!(
                NewAccount::new("alice", None, Some(bad), PASSWORD).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn the_password_meets_the_password_rules() {
        assert!(NewAccount::new("alice", None, None, "too short").is_err());
    }
}
