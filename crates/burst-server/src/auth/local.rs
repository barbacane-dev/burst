//! Burst's own accounts (ADR-015): the access tokens Burst signs, the
//! sessions their refresh tokens keep alive, the throttle on failed sign-ins,
//! and the device tokens that tell a device which signed in before apart.
//!
//! Access tokens are ES256 JWTs, which Barbacane's `oidc-auth` and Burst's own
//! verifier both accept. They name the user in `sub` and the session in `sid`;
//! a token whose session has ended is refused, so signing out takes effect at
//! once.

use std::time::Duration;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use aws_lc_rs::{hkdf, hmac};
use jsonwebtoken::jwk::{Jwk, PublicKeyUse};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use rand::RngExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use super::password;
use super::throttle::{LoginThrottle, Subject};
use crate::config::LocalAccountsConfig;
use crate::db;
use crate::error::ApiError;

/// The `aud` claim of every token Burst signs: the audience the gateway's
/// `oidc-auth` requires.
pub const AUDIENCE: &str = "burst";

/// Every refresh token starts with this. It also starts like an API key, so a
/// refresh token sent as a bearer token is looked up as one and refused.
const REFRESH_PREFIX: &str = "burst_rt_";

/// How long after a refresh the refresh token it replaced still refreshes,
/// getting the same new one: for tabs refreshing at once, and for a retry
/// after a response that never arrived. Later, it ends the session.
pub const REUSE_GRACE: jiff::SignedDuration = jiff::SignedDuration::from_secs(60);

/// Every setup token Burst generates starts with this.
const SETUP_PREFIX: &str = "burst_st_";

/// Every device token starts with this.
const DEVICE_PREFIX: &str = "burst_dv_";
/// How long a device token tells its device apart at sign-in.
const DEVICE_TOKEN_TTL: jiff::SignedDuration = jiff::SignedDuration::from_hours(90 * 24);

pub struct LocalAuth {
    config: LocalAccountsConfig,
    /// Newest first: the first signs, all verify.
    keys: Vec<Key>,
    throttle: LoginThrottle,
    setup_token: SetupToken,
}

/// The token the first-run bootstrap asks for: the configured one, or one
/// generated at start. Each instance generates its own, so instances sharing a
/// database need a configured one.
pub struct SetupToken {
    value: String,
    generated: bool,
}

impl SetupToken {
    pub fn new(configured: Option<&str>) -> Self {
        match configured {
            Some(value) => Self {
                value: value.to_owned(),
                generated: false,
            },
            None => {
                let bytes: [u8; 16] = rand::rng().random();
                Self {
                    value: format!("{SETUP_PREFIX}{}", hex::encode(bytes)),
                    generated: true,
                }
            }
        }
    }

    /// The token when Burst generated it, for the operator to read in the logs.
    pub fn generated(&self) -> Option<&str> {
        self.generated.then_some(self.value.as_str())
    }

    /// Whether `presented` is the token. Compares digests in constant time,
    /// so neither the length nor a matching prefix shows in the timing.
    pub fn matches(&self, presented: &str) -> bool {
        aws_lc_rs::constant_time::verify_slices_are_equal(&hash(presented), &hash(&self.value))
            .is_ok()
    }
}

struct Key {
    kid: String,
    encoding: EncodingKey,
    decoding: DecodingKey,
    jwk: Jwk,
    /// Signs device tokens; derived from the private key.
    device: hmac::Key,
}

#[derive(Debug, Serialize, Deserialize)]
struct Claims {
    iss: String,
    aud: String,
    sub: String,
    sid: String,
    groups: Vec<String>,
    iat: i64,
    exp: i64,
}

/// The user and session a token Burst signed names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalSubject {
    pub user_id: Uuid,
    pub session_id: Uuid,
}

/// The tokens a sign-in or a refresh hands out.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub access_token: String,
    pub token_type: &'static str,
    /// Seconds until the access token expires.
    pub expires_in: u64,
    /// Absent from a response that hands the refresh token out as a cookie.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    /// Seconds the refresh token lasts without being used.
    pub refresh_token_expires_in: u64,
    /// Given when a session starts, for the client to send with its next
    /// sign-ins to this account: they count apart from other failures.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_token: Option<String>,
}

impl LocalAuth {
    /// Loads the signing keys, generating the first one on an empty database.
    pub async fn load(pool: &PgPool, config: LocalAccountsConfig) -> Result<Self, String> {
        let rows = db::signing_keys::ensure_one(pool, generate_key).await?;
        let keys = rows.iter().map(Key::from_row).collect::<Result<_, _>>()?;
        let throttle = LoginThrottle::new(
            config.max_failed_logins,
            Duration::from_secs(config.failed_login_window_secs),
        );
        let setup_token = SetupToken::new(config.setup_token.as_deref());
        Ok(Self {
            config,
            keys,
            throttle,
            setup_token,
        })
    }

    pub fn config(&self) -> &LocalAccountsConfig {
        &self.config
    }

    pub fn setup_token(&self) -> &SetupToken {
        &self.setup_token
    }

    /// The public keys, as the JWK Set served at `/.well-known/jwks.json`.
    pub fn jwks(&self) -> serde_json::Value {
        serde_json::json!({ "keys": self.keys.iter().map(|k| &k.jwk).collect::<Vec<_>>() })
    }

    fn issue(&self, user: &db::users::UserRow, session_id: Uuid) -> Result<String, ApiError> {
        let key = self
            .keys
            .first()
            .ok_or_else(|| ApiError::Internal("no signing key".into()))?;
        let now = jiff::Timestamp::now().as_second();
        let ttl = i64::try_from(self.config.access_token_ttl_secs).unwrap_or(i64::MAX);
        let claims = Claims {
            iss: self.config.issuer.clone(),
            aud: AUDIENCE.into(),
            sub: burst_core::id::format_user_id(user.id),
            sid: session_id.to_string(),
            groups: vec![user.role.clone()],
            iat: now,
            exp: now.saturating_add(ttl),
        };
        let mut header = Header::new(Algorithm::ES256);
        header.kid = Some(key.kid.clone());
        jsonwebtoken::encode(&header, &claims, &key.encoding)
            .map_err(|e| ApiError::Internal(format!("cannot sign an access token: {e}")))
    }

    /// The subject of a token Burst signed. `None` when no key of Burst's
    /// signed it, so another issuer may verify it; `Some(Err)` when one did
    /// but the token is not valid.
    pub fn verify(&self, token: &str) -> Option<Result<LocalSubject, ApiError>> {
        let header = jsonwebtoken::decode_header(token).ok()?;
        let kid = header.kid?;
        let key = self.keys.iter().find(|k| k.kid == kid)?;
        let mut validation = Validation::new(Algorithm::ES256);
        validation.set_issuer(&[&self.config.issuer]);
        validation.set_audience(&[AUDIENCE]);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        Some(
            jsonwebtoken::decode::<Claims>(token, &key.decoding, &validation)
                .map_err(|e| {
                    tracing::debug!(reason = %e, "access token refused");
                    ApiError::Unauthorized
                })
                .and_then(|data| subject(&data.claims.sub, &data.claims.sid)),
        )
    }

    /// The subject of the claims a gateway verified, when Burst issued them.
    pub fn subject_from_claims(&self, claims: &serde_json::Value) -> Option<LocalSubject> {
        if claims.get("iss")?.as_str()? != self.config.issuer {
            return None;
        }
        subject(claims.get("sub")?.as_str()?, claims.get("sid")?.as_str()?).ok()
    }

    /// Signs `login` in with `password`. `login` is a username, or an email
    /// address. `device_token`, which an earlier sign-in to the account gave,
    /// counts its failures apart from the account's.
    pub async fn sign_in(
        &self,
        pool: &PgPool,
        login: &str,
        password: &str,
        device_token: Option<&str>,
    ) -> Result<Tokens, ApiError> {
        let user = find_login(pool, login).await?;
        let subject = match &user {
            Some(user) => match device_token.and_then(|t| self.device_holder(t)) {
                Some((holder, mac)) if holder == user.id => Subject::Device(user.id, mac),
                _ => Subject::Account(user.id),
            },
            None => Subject::unknown(login),
        };
        // Counted as a failure until it succeeds, so attempts made at once
        // cannot all pass the check.
        if let Err(retry_after_secs) = self.throttle.attempt(&subject) {
            return Err(ApiError::TooManyRequests {
                detail: "too many failed sign-ins for this username: try again later".into(),
                retry_after_secs,
            });
        }
        let stored = user
            .as_ref()
            .filter(|u| !u.is_bot && u.deactivated_at.is_none())
            .and_then(|u| u.password_hash.clone());
        let matches = password::verify_in_turn(password.to_owned(), stored)
            .await
            .map_err(ApiError::Internal)?;
        let Some(user) = user.filter(|_| matches) else {
            return Err(ApiError::InvalidCredentials);
        };
        self.throttle.clear(&subject);
        self.start_session(pool, &user).await
    }

    /// Checks the password of `user`, signed in, who gives it to change it.
    /// Counted with the account's failed sign-ins, so a stolen access token
    /// gets no more guesses than a sign-in would.
    pub async fn check_password(
        &self,
        user: &db::users::UserRow,
        password: &str,
    ) -> Result<(), ApiError> {
        let subject = Subject::Account(user.id);
        if let Err(retry_after_secs) = self.throttle.attempt(&subject) {
            return Err(ApiError::TooManyRequests {
                detail: "too many wrong passwords for this account: try again later".into(),
                retry_after_secs,
            });
        }
        let matches = password::verify_in_turn(password.to_owned(), user.password_hash.clone())
            .await
            .map_err(ApiError::Internal)?;
        if !matches {
            return Err(ApiError::WrongPassword);
        }
        self.throttle.clear(&subject);
        Ok(())
    }

    /// Opens a session for `user`, who has just proved who they are.
    pub async fn start_session(
        &self,
        pool: &PgPool,
        user: &db::users::UserRow,
    ) -> Result<Tokens, ApiError> {
        let keep = jiff::SignedDuration::from_secs(
            i64::try_from(self.config.refresh_token_ttl_secs).unwrap_or(i64::MAX),
        );
        if let Err(e) = db::sessions::prune(pool, user.id, keep).await {
            tracing::warn!(user_id = %user.id, error = %e, "failed to prune ended sessions");
        }
        let session_id = burst_core::id::new_id();
        let refresh = new_refresh_token();
        db::sessions::create(
            pool,
            session_id,
            user.id,
            &hash(&refresh),
            self.refresh_expiry(),
        )
        .await?;
        let mut tokens = self.tokens(user, session_id, refresh)?;
        tokens.device_token = self.device_token(user.id);
        Ok(tokens)
    }

    /// Exchanges a refresh token for new tokens, rotating the refresh token.
    /// The new refresh token is derived from the one presented and a random
    /// salt, so the replaced token presented again within `REUSE_GRACE` gets
    /// the same one back; presented later, it ends its session.
    pub async fn refresh(&self, pool: &PgPool, refresh_token: &str) -> Result<Tokens, ApiError> {
        let presented = hash(refresh_token);
        let mut tx = pool.begin().await?;
        let session = db::sessions::find_for_update(&mut tx, &presented)
            .await?
            .ok_or(ApiError::Unauthorized)?;
        let replayed = if session.previous_token_hash.as_deref() == Some(presented.as_slice()) {
            let Some(current) = replacement(&session, refresh_token) else {
                tracing::warn!(
                    session_id = %session.id,
                    user_id = %session.user_id,
                    "a rotated refresh token was used again: ending the session"
                );
                db::sessions::revoke(&mut *tx, session.id).await?;
                tx.commit().await?;
                return Err(ApiError::Unauthorized);
            };
            Some(current)
        } else {
            None
        };
        let ended =
            session.revoked_at.is_some() || session.expires_at.to_jiff() <= jiff::Timestamp::now();
        if ended {
            return Err(ApiError::Unauthorized);
        }
        // In the transaction: a refresh waiting for the session's lock holds a
        // connection, so one taken from the pool here could wait for it.
        let user = db::users::find_by_id(&mut *tx, session.user_id).await?;
        let Some(user) = user.filter(|u| !u.is_bot && u.deactivated_at.is_none()) else {
            db::sessions::revoke(&mut *tx, session.id).await?;
            tx.commit().await?;
            return Err(ApiError::Unauthorized);
        };
        let refresh = match replayed {
            Some(current) => current,
            None => {
                let salt: [u8; 32] = rand::rng().random();
                let refresh = derive_refresh_token(refresh_token, &salt);
                db::sessions::rotate(
                    &mut tx,
                    session.id,
                    &hash(&refresh),
                    &salt,
                    self.refresh_expiry(),
                )
                .await?;
                refresh
            }
        };
        tx.commit().await?;
        self.tokens(&user, session.id, refresh)
    }

    /// Ends the session a refresh token belongs to. An unknown token is not an
    /// error: the session is over either way.
    pub async fn sign_out(&self, pool: &PgPool, refresh_token: &str) -> Result<(), ApiError> {
        let mut tx = pool.begin().await?;
        if let Some(session) = db::sessions::find_for_update(&mut tx, &hash(refresh_token)).await? {
            db::sessions::revoke(&mut *tx, session.id).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    fn tokens(
        &self,
        user: &db::users::UserRow,
        session_id: Uuid,
        refresh_token: String,
    ) -> Result<Tokens, ApiError> {
        Ok(Tokens {
            access_token: self.issue(user, session_id)?,
            token_type: "Bearer",
            expires_in: self.config.access_token_ttl_secs,
            refresh_token: Some(refresh_token),
            refresh_token_expires_in: self.config.refresh_token_ttl_secs,
            device_token: None,
        })
    }

    /// A device token for `user_id`: the user ID and the expiry, then their
    /// HMAC-SHA256 under the newest key.
    fn device_token(&self, user_id: Uuid) -> Option<String> {
        let key = self.keys.first()?;
        let expires = jiff::Timestamp::now()
            .checked_add(DEVICE_TOKEN_TTL)
            .ok()?
            .as_second();
        let mut payload = [0u8; 24];
        payload[..16].copy_from_slice(user_id.as_bytes());
        payload[16..].copy_from_slice(&expires.to_be_bytes());
        let mac = hmac::sign(&key.device, &payload);
        Some(format!(
            "{DEVICE_PREFIX}{}{}",
            hex::encode(payload),
            hex::encode(mac.as_ref())
        ))
    }

    /// The user a device token was given to, and its MAC, while the token
    /// lasts and one of Burst's keys made it.
    fn device_holder(&self, token: &str) -> Option<(Uuid, [u8; 32])> {
        let bytes = hex::decode(token.strip_prefix(DEVICE_PREFIX)?).ok()?;
        let (payload, mac) = bytes.split_at_checked(24)?;
        let mac: [u8; 32] = mac.try_into().ok()?;
        self.keys
            .iter()
            .find(|k| hmac::verify(&k.device, payload, &mac).is_ok())?;
        let user_id = Uuid::from_slice(&payload[..16]).ok()?;
        let expires = i64::from_be_bytes(payload[16..].try_into().ok()?);
        (expires > jiff::Timestamp::now().as_second()).then_some((user_id, mac))
    }

    fn refresh_expiry(&self) -> jiff::Timestamp {
        let ttl = jiff::SignedDuration::from_secs(
            i64::try_from(self.config.refresh_token_ttl_secs).unwrap_or(i64::MAX),
        );
        jiff::Timestamp::now()
            .checked_add(ttl)
            .unwrap_or(jiff::Timestamp::MAX)
    }
}

impl Key {
    fn from_row(row: &db::signing_keys::SigningKeyRow) -> Result<Self, String> {
        if row.algorithm != "ES256" {
            return Err(format!(
                "signing key {} uses {}, not ES256",
                row.id, row.algorithm
            ));
        }
        let kid = row.id.to_string();
        let encoding = EncodingKey::from_ec_der(&row.private_key);
        let mut jwk = Jwk::from_encoding_key(&encoding, Algorithm::ES256)
            .map_err(|e| format!("signing key {kid}: {e}"))?;
        jwk.common.key_id = Some(kid.clone());
        jwk.common.public_key_use = Some(PublicKeyUse::Signature);
        let decoding =
            DecodingKey::from_jwk(&jwk).map_err(|e| format!("signing key {kid}: {e}"))?;
        let device = hkdf::Salt::new(hkdf::HKDF_SHA256, b"burst device token")
            .extract(&row.private_key)
            .expand(&[b"v1"], hmac::HMAC_SHA256)
            .map(hmac::Key::from)
            .map_err(|_| format!("signing key {kid}: cannot derive the device token key"))?;
        Ok(Self {
            kid,
            encoding,
            decoding,
            jwk,
            device,
        })
    }
}

fn generate_key() -> Result<db::signing_keys::SigningKeyRow, String> {
    let pkcs8 =
        EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new())
            .map_err(|_| "cannot generate a signing key".to_string())?;
    Ok(db::signing_keys::SigningKeyRow {
        id: burst_core::id::new_id(),
        algorithm: "ES256".into(),
        private_key: pkcs8.as_ref().to_vec(),
    })
}

fn subject(sub: &str, sid: &str) -> Result<LocalSubject, ApiError> {
    let user_id = sub
        .strip_prefix("usr_")
        .and_then(|id| Uuid::parse_str(id).ok())
        .ok_or(ApiError::Unauthorized)?;
    let session_id = Uuid::parse_str(sid).map_err(|_| ApiError::Unauthorized)?;
    Ok(LocalSubject {
        user_id,
        session_id,
    })
}

/// The account `login` names: with an `@`, the one with that email address,
/// else the one with that username. A Burst account's username has no `@`,
/// so a username an identity provider gave cannot stand for an email address.
async fn find_login(pool: &PgPool, login: &str) -> Result<Option<db::users::UserRow>, sqlx::Error> {
    let login = login.trim();
    if login.contains('@') {
        db::users::find_by_email(pool, login).await
    } else {
        db::users::find_by_username(pool, login).await
    }
}

/// The session's current refresh token, when `replaced` is the token its last
/// refresh replaced and that refresh was within `REUSE_GRACE`.
fn replacement(session: &db::sessions::SessionRow, replaced: &str) -> Option<String> {
    let salt = session.rotation_salt.as_deref()?;
    let since = jiff::Timestamp::now().duration_since(session.refreshed_at.to_jiff());
    if since > REUSE_GRACE {
        return None;
    }
    let current = derive_refresh_token(replaced, salt);
    (hash(&current) == session.token_hash).then_some(current)
}

/// The refresh token that replaces `previous`: HMAC-SHA256 of it, keyed with
/// `salt`. Without the salt, which only the database holds, no one can tell
/// it from `previous`.
fn derive_refresh_token(previous: &str, salt: &[u8]) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, salt);
    let mac = hmac::sign(&key, previous.as_bytes());
    format!("{REFRESH_PREFIX}{}", hex::encode(mac.as_ref()))
}

fn new_refresh_token() -> String {
    let bytes: [u8; 32] = rand::rng().random();
    format!("{REFRESH_PREFIX}{}", hex::encode(bytes))
}

fn hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refresh_token_is_long_random_and_looks_like_an_api_key() {
        let token = new_refresh_token();
        assert!(token.starts_with(REFRESH_PREFIX));
        assert_eq!(token.len(), REFRESH_PREFIX.len() + 64);
        assert!(super::super::api_key::looks_like_key(&token));
        assert_ne!(new_refresh_token(), token);
    }

    #[test]
    fn a_derived_refresh_token_depends_on_both_the_previous_one_and_the_salt() {
        let previous = new_refresh_token();
        let derived = derive_refresh_token(&previous, &[1; 32]);
        assert!(derived.starts_with(REFRESH_PREFIX));
        assert_eq!(derived.len(), REFRESH_PREFIX.len() + 64);
        assert_eq!(derive_refresh_token(&previous, &[1; 32]), derived);
        assert_ne!(derive_refresh_token(&previous, &[2; 32]), derived);
        assert_ne!(
            derive_refresh_token(&new_refresh_token(), &[1; 32]),
            derived
        );
    }

    #[test]
    fn a_configured_setup_token_is_used_as_given() {
        let token = SetupToken::new(Some("configured-setup-token"));
        assert_eq!(token.generated(), None, "not logged");
        assert!(token.matches("configured-setup-token"));
        for wrong in [
            "",
            "configured-setup-toke",
            "configured-setup-tokenx",
            "Configured-setup-token",
        ] {
            assert!(!token.matches(wrong), "{wrong:?}");
        }
    }

    #[test]
    fn a_setup_token_is_generated_when_none_is_configured() {
        let token = SetupToken::new(None);
        let value = token.generated().expect("generated").to_owned();
        assert!(value.starts_with(SETUP_PREFIX));
        assert_eq!(value.len(), SETUP_PREFIX.len() + 32);
        assert!(token.matches(&value));
        assert!(!token.matches(SETUP_PREFIX));
        let other = SetupToken::new(None);
        assert!(!other.matches(&value), "each start generates its own");
    }

    #[test]
    fn a_subject_needs_a_user_id_and_a_session_id() {
        let user = Uuid::now_v7();
        let session = Uuid::now_v7();
        assert_eq!(
            subject(&format!("usr_{user}"), &session.to_string()).ok(),
            Some(LocalSubject {
                user_id: user,
                session_id: session
            })
        );
        assert!(subject(&user.to_string(), &session.to_string()).is_err());
        assert!(subject(&format!("usr_{user}"), "session").is_err());
    }
}
