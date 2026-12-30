//! Creating local accounts (ADR-015): the rules every new account meets, the
//! first-run bootstrap, the admins an operator creates, the accounts an admin
//! creates, invitations, and registration.

use rand::RngExt;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::auth::password;
use crate::db;
use crate::error::ApiError;

const MAX_USERNAME_LENGTH: usize = 64;
const MAX_DISPLAY_NAME_LENGTH: usize = 128;
const MAX_EMAIL_LENGTH: usize = 320;
const MAX_NOTE_LENGTH: usize = 200;

/// Every invitation token starts with this.
const INVITATION_PREFIX: &str = "burst_inv_";
/// How long an invitation can be used.
pub const INVITATION_TTL: jiff::SignedDuration = jiff::SignedDuration::from_hours(24);
/// The roles an invitation grants: any but admin.
pub const INVITATION_ROLES: [&str; 4] = ["integrator", "moderator", "member", "guest"];
/// The roles an admin gives the accounts they create: any.
pub const ROLES: [&str; 5] = ["admin", "integrator", "moderator", "member", "guest"];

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
    /// An admin, from the admin API.
    Admin,
    /// Registration with an invitation.
    Invitation,
    /// Registration without one, while it is open.
    Registration,
}

impl Origin {
    fn as_str(self) -> &'static str {
        match self {
            Origin::Bootstrap => "bootstrap",
            Origin::Cli => "cli",
            Origin::Admin => "admin",
            Origin::Invitation => "invitation",
            Origin::Registration => "registration",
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
        let email = email
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .map(check_email)
            .transpose()?;
        password::check_new(password).map_err(ApiError::BadRequest)?;
        Ok(Self {
            username: username.to_string(),
            display_name: display_name.to_string(),
            email: email.map(str::to_string),
            password: password.to_string(),
        })
    }

    fn row(self, password_hash: String, role: &str) -> db::users::CreateUser {
        db::users::CreateUser {
            id: burst_core::id::new_id(),
            username: self.username,
            display_name: self.display_name,
            email: self.email,
            password_hash: Some(password_hash),
            external_id: None,
            role: role.into(),
        }
    }

    async fn into_row(self, role: &str) -> Result<db::users::CreateUser, ApiError> {
        let hash = hash(self.password.clone()).await?;
        Ok(self.row(hash, role))
    }
}

/// `email`, trimmed, when it is shaped like an email address: up to 320
/// characters, no whitespace, one `@` after a non-empty local part, and a
/// domain with a dot. Every account's email address follows this rule, since
/// one with an `@` signs in.
pub fn check_email(email: &str) -> Result<&str, ApiError> {
    let email = email.trim();
    let shaped = email.chars().count() <= MAX_EMAIL_LENGTH
        && !email.chars().any(char::is_whitespace)
        && email.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty() && !domain.contains('@') && domain.contains('.')
        });
    if shaped {
        Ok(email)
    } else {
        Err(ApiError::BadRequest(format!(
            "'{email}' is not an email address"
        )))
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
    let row = account.into_row("admin").await?;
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
    ensure_available(pool, &account).await?;
    let row = account.into_row("admin").await?;
    let user = db::users::create(pool, &row).await?;
    record(pool, &user, origin).await;
    Ok(user)
}

/// Creates an account with a password and `role`, any of `ROLES`, as an admin.
pub async fn create_user(
    pool: &PgPool,
    account: NewAccount,
    role: &str,
    actor: db::audit_log::Actor,
) -> Result<db::users::UserRow, ApiError> {
    if !ROLES.contains(&role) {
        return Err(ApiError::BadRequest(
            "role must be admin, integrator, moderator, member, or guest".into(),
        ));
    }
    ensure_available(pool, &account).await?;
    let row = account.into_row(role).await?;
    let user = db::users::create(pool, &row).await?;
    record_by(pool, &user, Origin::Admin, actor).await;
    Ok(user)
}

/// Refuses an account whose username or email address another user has.
async fn ensure_available(pool: &PgPool, account: &NewAccount) -> Result<(), ApiError> {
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
    Ok(())
}

/// An invitation, with the token its link carries: shown once.
pub struct CreatedInvitation {
    pub invitation: db::invitations::InvitationRow,
    pub token: String,
}

fn token_hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

/// Invites someone to create an account with `role`, any but admin, within
/// `INVITATION_TTL`. `note` reminds the admins whom it is for.
pub async fn invite(
    pool: &PgPool,
    role: &str,
    note: Option<&str>,
    actor: db::audit_log::Actor,
) -> Result<CreatedInvitation, ApiError> {
    if !INVITATION_ROLES.contains(&role) {
        return Err(ApiError::BadRequest(
            "an invitation grants integrator, moderator, member or guest".into(),
        ));
    }
    let note = note.map(str::trim).filter(|n| !n.is_empty());
    if note.is_some_and(|n| n.chars().count() > MAX_NOTE_LENGTH || n.chars().any(char::is_control))
    {
        return Err(ApiError::BadRequest(format!(
            "a note has up to {MAX_NOTE_LENGTH} characters and no control characters"
        )));
    }
    let bytes: [u8; 32] = rand::rng().random();
    let token = format!("{INVITATION_PREFIX}{}", hex::encode(bytes));
    let invitation = db::invitations::create(
        pool,
        db::invitations::NewInvitation {
            id: burst_core::id::new_id(),
            token_hash: &token_hash(&token),
            role,
            note,
            created_by: actor.user_id,
            expires_at: jiff::Timestamp::now() + INVITATION_TTL,
        },
    )
    .await?;
    db::audit_log::insert(
        pool,
        burst_core::id::new_id(),
        actor,
        "invitation.created",
        "invitation",
        invitation.id,
        Some(serde_json::json!({ "role": role })),
    )
    .await?;
    Ok(CreatedInvitation { invitation, token })
}

/// Revokes an invitation that can still be used.
pub async fn revoke_invitation(
    pool: &PgPool,
    id: Uuid,
    actor: db::audit_log::Actor,
) -> Result<(), ApiError> {
    if !db::invitations::revoke(pool, id).await? {
        return Err(ApiError::NotFound("Invitation".into()));
    }
    db::audit_log::insert(
        pool,
        burst_core::id::new_id(),
        actor,
        "invitation.revoked",
        "invitation",
        id,
        None,
    )
    .await?;
    Ok(())
}

/// The invitation a token names, while it can be used.
pub async fn find_invitation(
    pool: &PgPool,
    token: &str,
) -> Result<db::invitations::InvitationRow, ApiError> {
    db::invitations::find_valid(pool, &token_hash(token))
        .await?
        .ok_or(ApiError::InvalidInvitation)
}

/// Creates an account: with the role an invitation grants, which it uses
/// up, or as a member while `open_registration` holds.
pub async fn register(
    pool: &PgPool,
    account: NewAccount,
    invitation: Option<&str>,
    open_registration: bool,
) -> Result<db::users::UserRow, ApiError> {
    let Some(token) = invitation else {
        if !open_registration {
            return Err(ApiError::Forbidden);
        }
        ensure_available(pool, &account).await?;
        let row = account.into_row("member").await?;
        let user = db::users::create(pool, &row).await?;
        record(pool, &user, Origin::Registration).await;
        return Ok(user);
    };
    find_invitation(pool, token).await?;
    ensure_available(pool, &account).await?;
    let password_hash = hash(account.password.clone()).await?;
    let mut tx = pool.begin().await?;
    let invitation = db::invitations::find_valid_for_update(&mut tx, &token_hash(token))
        .await?
        .ok_or(ApiError::InvalidInvitation)?;
    let user = db::users::insert(&mut *tx, &account.row(password_hash, &invitation.role)).await?;
    db::invitations::mark_accepted(&mut tx, invitation.id, user.id).await?;
    tx.commit().await?;
    record(pool, &user, Origin::Invitation).await;
    Ok(user)
}

/// The Argon2id hash of `password`, computed off the async runtime.
async fn hash(password: String) -> Result<String, ApiError> {
    password::hash_in_turn(password)
        .await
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
    db::users::set_password(pool, user.id, &hash, None).await?;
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

/// Changes the password of `user`, signed in, who gives the current one, and
/// ends their other sessions: all but `keep`, the one they changed it from.
pub async fn change_password(
    pool: &PgPool,
    local: &crate::auth::local::LocalAuth,
    user: &db::users::UserRow,
    current: &str,
    new: &str,
    keep: Option<Uuid>,
) -> Result<(), ApiError> {
    if user.is_bot {
        return Err(ApiError::BadRequest(
            "a bot signs in with API keys, not a password".into(),
        ));
    }
    if user.external_id.is_some() || user.password_hash.is_none() {
        return Err(ApiError::Conflict(
            "the account signs in through its identity provider".into(),
        ));
    }
    password::check_new(new).map_err(ApiError::BadRequest)?;
    local.check_password(user, current).await?;
    let hash = hash(new.to_owned()).await?;
    db::users::set_password(pool, user.id, &hash, keep).await?;
    db::audit_log::insert(
        pool,
        burst_core::id::new_id(),
        db::audit_log::Actor {
            user_id: user.id,
            api_key: None,
        },
        "user.password_changed",
        "user",
        user.id,
        None,
    )
    .await?;
    Ok(())
}

/// Records a new account, created by the account itself.
async fn record(pool: &PgPool, user: &db::users::UserRow, origin: Origin) {
    let actor = db::audit_log::Actor {
        user_id: user.id,
        api_key: None,
    };
    record_by(pool, user, origin, actor).await;
}

/// Records a new account, created by `actor`. The account exists either way,
/// so a failure is logged, not returned.
async fn record_by(
    pool: &PgPool,
    user: &db::users::UserRow,
    origin: Origin,
    actor: db::audit_log::Actor,
) {
    let entry = db::audit_log::insert(
        pool,
        burst_core::id::new_id(),
        actor,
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
            "alice@bob@example.org",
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
