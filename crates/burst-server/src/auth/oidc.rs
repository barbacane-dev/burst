//! Bearer token verification for `oidc` mode (ADR-014).
//!
//! The rules are those of Barbacane's `oidc-auth` plugin, so the standalone and
//! gateway tiers accept the same tokens: RS256/384/512 and ES256/384 only, keys
//! chosen by RFC 8725, the consumer taken from `sub`, and the groups read the
//! same way.

use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use jsonwebtoken::jwk::Jwk;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use serde_json::Value;
use tokio::sync::{Mutex, RwLock};

use crate::config::{OidcConfig, is_permitted_idp_url};

/// Largest discovery document or key set read from the identity provider.
const MAX_DOCUMENT_BYTES: usize = 1024 * 1024;

/// Shortest time between two fetches from the identity provider, so tokens
/// naming unknown keys cannot become a stream of fetches.
const MIN_FETCH_INTERVAL: Duration = Duration::from_secs(10);

#[derive(Debug, thiserror::Error)]
pub enum VerifyError {
    #[error("malformed token")]
    Malformed,
    #[error("unsupported algorithm {0}")]
    UnsupportedAlgorithm(String),
    #[error("no signing key matches the token")]
    UnknownKey,
    #[error("token rejected: {0}")]
    Rejected(String),
    #[error("token has no subject")]
    MissingSubject,
    #[error("identity provider unavailable: {0}")]
    Unavailable(String),
}

pub struct OidcVerifier {
    config: OidcConfig,
    http: reqwest::Client,
    keys: RwLock<Option<Arc<KeySet>>>,
    /// When the identity provider was last asked, whether or not it answered.
    last_fetch: Mutex<Option<Instant>>,
    min_fetch_interval: Duration,
}

struct KeySet {
    /// The `iss` every token must carry.
    issuer: String,
    keys: Vec<CachedKey>,
    fetched_at: Instant,
}

struct CachedKey {
    kid: Option<String>,
    kty: String,
    alg: Option<String>,
    key_use: Option<String>,
    crv: Option<String>,
    key: DecodingKey,
}

#[derive(Clone, Copy)]
enum Refresh {
    IfStale,
    Now,
}

impl OidcVerifier {
    pub fn new(config: OidcConfig) -> Result<Self, reqwest::Error> {
        // A redirect must pass the same check as the URL it came from.
        let redirects = reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() < 3 && is_permitted_idp_url(attempt.url().as_str()) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        });
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(config.http_timeout_secs))
            .redirect(redirects)
            .build()?;
        Ok(Self {
            config,
            http,
            keys: RwLock::new(None),
            last_fetch: Mutex::new(None),
            min_fetch_interval: MIN_FETCH_INTERVAL,
        })
    }

    pub fn config(&self) -> &OidcConfig {
        &self.config
    }

    /// Fetches the discovery document and key set before the first request
    /// needs them.
    pub async fn prefetch(&self) -> Result<(), VerifyError> {
        self.key_set(Refresh::IfStale).await.map(|_| ())
    }

    /// Verifies `token` and returns its claims.
    pub async fn verify(&self, token: &str) -> Result<Value, VerifyError> {
        let header = decode_header(token).map_err(|_| VerifyError::Malformed)?;
        let family = Family::of(header.alg)
            .ok_or_else(|| VerifyError::UnsupportedAlgorithm(format!("{:?}", header.alg)))?;
        let kid = header.kid.as_deref();

        let mut set = self.key_set(Refresh::IfStale).await?;
        let mut key = find_key(&set, kid, &family);
        if key.is_none() {
            // A key ID the cached set lacks is how a key rotation shows up.
            set = self.key_set(Refresh::Now).await?;
            key = find_key(&set, kid, &family);
        }
        let key = key.ok_or(VerifyError::UnknownKey)?;

        let mut validation = Validation::new(header.alg);
        validation.leeway = self.config.clock_skew_secs;
        validation.validate_nbf = true;
        validation.set_issuer(&[&set.issuer]);
        let mut required = vec!["exp", "iss", "sub"];
        match &self.config.audience {
            Some(audience) => {
                validation.set_audience(&[audience]);
                required.push("aud");
            }
            None => validation.validate_aud = false,
        }
        validation.set_required_spec_claims(&required);

        let claims = decode::<Value>(token, &key, &validation)
            .map_err(|e| VerifyError::Rejected(e.to_string()))?
            .claims;
        match claims.get("sub").and_then(Value::as_str) {
            Some(sub) if !sub.is_empty() => Ok(claims),
            _ => Err(VerifyError::MissingSubject),
        }
    }

    /// The current key set, fetched when there is none, when it is older than
    /// `jwks_refresh_secs`, or when `refresh` is `Now`. At most one fetch runs at
    /// a time and none starts within `min_fetch_interval` of the last. While
    /// another request fetches, held keys are used rather than waited on. A
    /// failed fetch keeps the keys already held.
    async fn key_set(&self, refresh: Refresh) -> Result<Arc<KeySet>, VerifyError> {
        let current = self.keys.read().await.clone();
        if let (Refresh::IfStale, Some(set)) = (refresh, &current)
            && set.fetched_at.elapsed() < Duration::from_secs(self.config.jwks_refresh_secs)
        {
            return Ok(set.clone());
        }

        let mut last_fetch = match (refresh, &current) {
            (Refresh::IfStale, Some(set)) => match self.last_fetch.try_lock() {
                Ok(guard) => guard,
                Err(_) => return Ok(set.clone()),
            },
            _ => self.last_fetch.lock().await,
        };
        // Another request may have fetched while this one waited for the lock.
        if let Some(set) = self.keys.read().await.clone()
            && current.as_ref().is_none_or(|c| !Arc::ptr_eq(c, &set))
        {
            return Ok(set);
        }
        if last_fetch.is_some_and(|t| t.elapsed() < self.min_fetch_interval) {
            return current.ok_or_else(|| {
                VerifyError::Unavailable("the last attempt failed moments ago".into())
            });
        }
        *last_fetch = Some(Instant::now());

        match self.fetch().await {
            Ok(set) => {
                let set = Arc::new(set);
                *self.keys.write().await = Some(set.clone());
                Ok(set)
            }
            Err(e) => {
                tracing::warn!(error = %e, "could not fetch the OIDC signing keys");
                current.ok_or(e)
            }
        }
    }

    async fn fetch(&self) -> Result<KeySet, VerifyError> {
        let issuer_url = self.config.issuer_url.trim_end_matches('/');
        let discovery = self
            .get_json(&format!("{issuer_url}/.well-known/openid-configuration"))
            .await?;
        let field = |name: &str| {
            discovery
                .get(name)
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| {
                    VerifyError::Unavailable(format!("the discovery document has no {name}"))
                })
        };
        let discovered_issuer = field("issuer")?;
        let jwks_uri = field("jwks_uri")?;
        if !is_permitted_idp_url(&jwks_uri) {
            return Err(VerifyError::Unavailable(format!(
                "jwks_uri {jwks_uri} is not https, or http to a loopback address"
            )));
        }

        let jwks = self.get_json(&jwks_uri).await?;
        let keys = jwks
            .get("keys")
            .and_then(Value::as_array)
            .ok_or_else(|| VerifyError::Unavailable(format!("{jwks_uri} has no keys array")))?
            .iter()
            .filter_map(cached_key)
            .collect();

        let issuer = self
            .config
            .issuer_override
            .clone()
            .filter(|i| !i.is_empty())
            .unwrap_or(discovered_issuer);
        Ok(KeySet {
            issuer,
            keys,
            fetched_at: Instant::now(),
        })
    }

    async fn get_json(&self, url: &str) -> Result<Value, VerifyError> {
        let unavailable = |reason: String| VerifyError::Unavailable(format!("{url}: {reason}"));
        let response = self
            .http
            .get(url)
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|e| unavailable(e.to_string()))?;
        if !response.status().is_success() {
            return Err(unavailable(format!("status {}", response.status())));
        }
        let mut body = Vec::new();
        let mut chunks = response.bytes_stream();
        while let Some(chunk) = chunks.next().await {
            let chunk = chunk.map_err(|e| unavailable(e.to_string()))?;
            if body.len() + chunk.len() > MAX_DOCUMENT_BYTES {
                return Err(unavailable(format!(
                    "larger than {MAX_DOCUMENT_BYTES} bytes"
                )));
            }
            body.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&body).map_err(|e| unavailable(e.to_string()))
    }

    #[cfg(test)]
    fn with_min_fetch_interval(mut self, interval: Duration) -> Self {
        self.min_fetch_interval = interval;
        self
    }
}

/// What a key must be to verify a token signed with one algorithm.
struct Family {
    alg: &'static str,
    kty: &'static str,
    crv: Option<&'static str>,
}

impl Family {
    fn of(alg: Algorithm) -> Option<Self> {
        let (alg, kty, crv) = match alg {
            Algorithm::RS256 => ("RS256", "RSA", None),
            Algorithm::RS384 => ("RS384", "RSA", None),
            Algorithm::RS512 => ("RS512", "RSA", None),
            Algorithm::ES256 => ("ES256", "EC", Some("P-256")),
            Algorithm::ES384 => ("ES384", "EC", Some("P-384")),
            _ => return None,
        };
        Some(Self { alg, kty, crv })
    }

    /// RFC 8725: the key type and curve fit the algorithm, the key's own `alg`
    /// (if it declares one) is the token's, and it is never an encryption key.
    fn admits(&self, key: &CachedKey) -> bool {
        key.kty == self.kty
            && key.alg.as_deref().is_none_or(|a| a == self.alg)
            && key.key_use.as_deref().is_none_or(|u| u == "sig")
            && self.crv.is_none_or(|c| key.crv.as_deref() == Some(c))
    }
}

/// The key named by `kid`, or without one, the only key the algorithm admits:
/// picking the first of several would let a token verify against a key it was
/// not signed for.
fn find_key(set: &KeySet, kid: Option<&str>, family: &Family) -> Option<DecodingKey> {
    let mut admitted = set.keys.iter().filter(|k| family.admits(k));
    let key = match kid {
        Some(kid) => admitted.find(|k| k.kid.as_deref() == Some(kid)),
        None => match (admitted.next(), admitted.next()) {
            (Some(only), None) => Some(only),
            _ => None,
        },
    };
    key.map(|k| k.key.clone())
}

/// A JWKS entry Burst can verify with. Entries it cannot use (unknown key
/// types, encryption keys with algorithms it does not know) are skipped, so one
/// of them does not cost the whole set.
fn cached_key(entry: &Value) -> Option<CachedKey> {
    let text = |name: &str| entry.get(name).and_then(Value::as_str).map(str::to_string);
    let jwk: Jwk = serde_json::from_value(entry.clone()).ok()?;
    let key = DecodingKey::from_jwk(&jwk).ok()?;
    Some(CachedKey {
        kid: text("kid"),
        kty: text("kty")?,
        alg: text("alg"),
        key_use: text("use"),
        crv: text("crv"),
        key,
    })
}

/// The caller's groups, read as Barbacane's `oidc-auth` reads them.
///
/// With `groups_claim` (a name, or a JSON Pointer such as `/realm_access/roles`),
/// an array claim gives its strings and a string claim is split on `separator`,
/// or is one group without it. Without `groups_claim`, the groups are the words
/// of `scope`. `None` means the token says nothing about groups, which leaves a
/// stored role unchanged; it is never read as "no groups".
pub fn groups_from_claims(
    claims: &Value,
    groups_claim: Option<&str>,
    separator: Option<&str>,
) -> Option<Vec<String>> {
    let names: Vec<String> = match groups_claim {
        Some(claim) => {
            let pointer = if claim.starts_with('/') {
                claim.to_string()
            } else {
                format!("/{claim}")
            };
            match claims.pointer(&pointer)? {
                Value::Array(items) => items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect(),
                Value::String(s) => match separator {
                    Some(sep) => s
                        .split(sep)
                        .map(str::trim)
                        .filter(|g| !g.is_empty())
                        .map(str::to_string)
                        .collect(),
                    None if s.is_empty() => Vec::new(),
                    None => vec![s.clone()],
                },
                _ => return None,
            }
        }
        None => claims
            .get("scope")
            .and_then(Value::as_str)?
            .split_whitespace()
            .map(str::to_string)
            .collect(),
    };
    Some(names).filter(|n| !n.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use aws_lc_rs::rand::SystemRandom;
    use aws_lc_rs::signature::{
        ECDSA_P256_SHA256_FIXED_SIGNING, ECDSA_P384_SHA384_FIXED_SIGNING, EcdsaKeyPair,
    };
    use axum::extract::State;
    use axum::routing::get;
    use jsonwebtoken::{EncodingKey, Header, encode};
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// An identity provider on a loopback port: a discovery document and a key
    /// set the test can rotate, counting how often the key set is fetched.
    struct TestIssuer {
        url: String,
        jwks: Arc<std::sync::Mutex<Value>>,
        jwks_fetches: Arc<AtomicUsize>,
        healthy: Arc<std::sync::atomic::AtomicBool>,
    }

    #[derive(Clone)]
    struct IssuerState {
        url: String,
        jwks: Arc<std::sync::Mutex<Value>>,
        jwks_fetches: Arc<AtomicUsize>,
        healthy: Arc<std::sync::atomic::AtomicBool>,
    }

    impl TestIssuer {
        async fn start(keys: Vec<Value>) -> Self {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bind");
            let url = format!("http://{}", listener.local_addr().expect("addr"));
            let state = IssuerState {
                url: url.clone(),
                jwks: Arc::new(std::sync::Mutex::new(json!({ "keys": keys }))),
                jwks_fetches: Arc::new(AtomicUsize::new(0)),
                healthy: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            };
            let app = axum::Router::new()
                .route(
                    "/.well-known/openid-configuration",
                    get(|State(s): State<IssuerState>| async move {
                        if !s.healthy.load(Ordering::SeqCst) {
                            return Err(axum::http::StatusCode::SERVICE_UNAVAILABLE);
                        }
                        Ok(axum::Json(json!({
                            "issuer": s.url,
                            "jwks_uri": format!("{}/jwks", s.url),
                        })))
                    }),
                )
                .route(
                    "/jwks",
                    get(|State(s): State<IssuerState>| async move {
                        s.jwks_fetches.fetch_add(1, Ordering::SeqCst);
                        axum::Json(s.jwks.lock().expect("jwks").clone())
                    }),
                )
                .with_state(state.clone());
            tokio::spawn(async move { axum::serve(listener, app).await });
            Self {
                url,
                jwks: state.jwks,
                jwks_fetches: state.jwks_fetches,
                healthy: state.healthy,
            }
        }

        fn set_keys(&self, keys: Vec<Value>) {
            *self.jwks.lock().expect("jwks") = json!({ "keys": keys });
        }

        fn fetches(&self) -> usize {
            self.jwks_fetches.load(Ordering::SeqCst)
        }

        fn verifier(&self, configure: impl FnOnce(&mut OidcConfig)) -> OidcVerifier {
            let mut config = OidcConfig::new(self.url.clone());
            config.audience = Some("burst".into());
            configure(&mut config);
            OidcVerifier::new(config)
                .expect("verifier")
                .with_min_fetch_interval(Duration::ZERO)
        }
    }

    struct SigningKey {
        alg: Algorithm,
        kid: String,
        encoding: EncodingKey,
    }

    impl SigningKey {
        fn es256(kid: &str) -> Self {
            Self::ec(kid, Algorithm::ES256, &ECDSA_P256_SHA256_FIXED_SIGNING)
        }

        fn es384(kid: &str) -> Self {
            Self::ec(kid, Algorithm::ES384, &ECDSA_P384_SHA384_FIXED_SIGNING)
        }

        fn ec(
            kid: &str,
            alg: Algorithm,
            signing: &'static aws_lc_rs::signature::EcdsaSigningAlgorithm,
        ) -> Self {
            let pkcs8 = EcdsaKeyPair::generate_pkcs8(signing, &SystemRandom::new()).expect("key");
            Self {
                alg,
                kid: kid.into(),
                encoding: EncodingKey::from_ec_der(pkcs8.as_ref()),
            }
        }

        fn rs256(kid: &str) -> Self {
            let pair = aws_lc_rs::rsa::KeyPair::generate(aws_lc_rs::rsa::KeySize::Rsa2048)
                .expect("rsa key");
            let der = aws_lc_rs::encoding::AsDer::<aws_lc_rs::encoding::Pkcs8V1Der>::as_der(&pair)
                .expect("pkcs8");
            Self {
                alg: Algorithm::RS256,
                kid: kid.into(),
                encoding: EncodingKey::from_rsa_der(&pkcs1_from_pkcs8(der.as_ref())),
            }
        }

        /// The public half as a JWKS entry, with `kid`, `alg` and `use`.
        fn jwk(&self) -> Value {
            let mut jwk = serde_json::to_value(
                Jwk::from_encoding_key(&self.encoding, self.alg).expect("jwk"),
            )
            .expect("json");
            jwk["kid"] = json!(self.kid);
            jwk["use"] = json!("sig");
            jwk
        }

        fn sign(&self, claims: &Value) -> String {
            let mut header = Header::new(self.alg);
            header.kid = Some(self.kid.clone());
            encode(&header, claims, &self.encoding).expect("token")
        }

        fn sign_without_kid(&self, claims: &Value) -> String {
            encode(&Header::new(self.alg), claims, &self.encoding).expect("token")
        }
    }

    /// The `RSAPrivateKey` (PKCS #1) inside a `PrivateKeyInfo` (PKCS #8):
    /// jsonwebtoken reads RSA keys as the former, aws-lc-rs exports the latter.
    fn pkcs1_from_pkcs8(der: &[u8]) -> Vec<u8> {
        /// The tag, contents and remainder of the DER element `input` starts with.
        fn element(input: &[u8]) -> (u8, &[u8], &[u8]) {
            let (len, header) = match input[1] {
                n if n < 0x80 => (usize::from(n), 2),
                n => {
                    let count = usize::from(n & 0x7f);
                    let len = input[2..2 + count]
                        .iter()
                        .fold(0, |acc, b| (acc << 8) | usize::from(*b));
                    (len, 2 + count)
                }
            };
            (
                input[0],
                &input[header..header + len],
                &input[header + len..],
            )
        }
        let (_, info, _) = element(der);
        let (_, _, rest) = element(info); // version
        let (_, _, rest) = element(rest); // privateKeyAlgorithm
        let (tag, key, _) = element(rest); // privateKey
        assert_eq!(tag, 0x04, "privateKey is an OCTET STRING");
        key.to_vec()
    }

    fn now() -> i64 {
        jiff::Timestamp::now().as_second()
    }

    fn claims(issuer: &TestIssuer) -> Value {
        json!({
            "iss": issuer.url,
            "sub": "user-123",
            "aud": "burst",
            "exp": now() + 300,
            "name": "Alice Smith",
        })
    }

    #[tokio::test]
    async fn a_valid_token_yields_its_claims() {
        let key = SigningKey::es256("k1");
        let issuer = TestIssuer::start(vec![key.jwk()]).await;
        let verifier = issuer.verifier(|_| {});

        let claims = verifier
            .verify(&key.sign(&claims(&issuer)))
            .await
            .expect("valid");
        assert_eq!(claims["sub"], "user-123");
        assert_eq!(claims["name"], "Alice Smith");
    }

    #[tokio::test]
    async fn rs256_and_es384_tokens_verify_too() {
        let rsa = SigningKey::rs256("rsa");
        let p384 = SigningKey::es384("p384");
        let issuer = TestIssuer::start(vec![rsa.jwk(), p384.jwk()]).await;
        let verifier = issuer.verifier(|_| {});

        verifier
            .verify(&rsa.sign(&claims(&issuer)))
            .await
            .expect("rs256");
        verifier
            .verify(&p384.sign(&claims(&issuer)))
            .await
            .expect("es384");
    }

    #[tokio::test]
    async fn a_token_from_another_issuer_is_rejected() {
        let key = SigningKey::es256("k1");
        let issuer = TestIssuer::start(vec![key.jwk()]).await;
        let verifier = issuer.verifier(|_| {});

        let mut c = claims(&issuer);
        c["iss"] = json!("https://elsewhere.example");
        let err = verifier
            .verify(&key.sign(&c))
            .await
            .expect_err("wrong issuer");
        assert!(matches!(err, VerifyError::Rejected(_)), "{err}");
    }

    #[tokio::test]
    async fn the_issuer_override_replaces_the_discovered_issuer() {
        let key = SigningKey::es256("k1");
        let issuer = TestIssuer::start(vec![key.jwk()]).await;
        let verifier = issuer.verifier(|c| {
            c.issuer_override = Some("https://login.example/realms/burst".into());
        });

        let mut c = claims(&issuer);
        assert!(verifier.verify(&key.sign(&c)).await.is_err());
        c["iss"] = json!("https://login.example/realms/burst");
        verifier
            .verify(&key.sign(&c))
            .await
            .expect("overridden issuer");
    }

    #[tokio::test]
    async fn the_audience_is_checked_when_one_is_configured() {
        let key = SigningKey::es256("k1");
        let issuer = TestIssuer::start(vec![key.jwk()]).await;
        let mut c = claims(&issuer);
        c["aud"] = json!("another-app");

        let strict = issuer.verifier(|_| {});
        let err = strict
            .verify(&key.sign(&c))
            .await
            .expect_err("wrong audience");
        assert!(matches!(err, VerifyError::Rejected(_)), "{err}");

        let open = issuer.verifier(|c| c.audience = None);
        open.verify(&key.sign(&c)).await.expect("any audience");
    }

    #[tokio::test]
    async fn expiry_is_judged_with_the_configured_clock_skew() {
        let key = SigningKey::es256("k1");
        let issuer = TestIssuer::start(vec![key.jwk()]).await;
        let verifier = issuer.verifier(|c| c.clock_skew_secs = 60);

        let mut c = claims(&issuer);
        c["exp"] = json!(now() - 30);
        verifier
            .verify(&key.sign(&c))
            .await
            .expect("within the skew");
        c["exp"] = json!(now() - 120);
        let err = verifier.verify(&key.sign(&c)).await.expect_err("expired");
        assert!(matches!(err, VerifyError::Rejected(_)), "{err}");
    }

    #[tokio::test]
    async fn a_token_not_yet_valid_is_judged_with_the_clock_skew() {
        let key = SigningKey::es256("k1");
        let issuer = TestIssuer::start(vec![key.jwk()]).await;
        let verifier = issuer.verifier(|c| c.clock_skew_secs = 60);

        let mut c = claims(&issuer);
        c["nbf"] = json!(now() + 30);
        verifier
            .verify(&key.sign(&c))
            .await
            .expect("within the skew");
        c["nbf"] = json!(now() + 120);
        let err = verifier
            .verify(&key.sign(&c))
            .await
            .expect_err("not yet valid");
        assert!(matches!(err, VerifyError::Rejected(_)), "{err}");
    }

    #[tokio::test]
    async fn a_redirect_to_plain_http_is_not_followed() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let url = format!("http://{}", listener.local_addr().expect("addr"));
        let app = axum::Router::new().route(
            "/.well-known/openid-configuration",
            get(|| async {
                axum::response::Redirect::temporary(
                    "http://idp.example/.well-known/openid-configuration",
                )
            }),
        );
        tokio::spawn(async move { axum::serve(listener, app).await });

        let verifier = OidcVerifier::new(OidcConfig::new(url)).expect("verifier");
        let err = verifier.prefetch().await.expect_err("redirect refused");
        assert!(err.to_string().contains("307"), "{err}");
    }

    #[tokio::test]
    async fn a_token_without_a_subject_is_rejected() {
        let key = SigningKey::es256("k1");
        let issuer = TestIssuer::start(vec![key.jwk()]).await;
        let verifier = issuer.verifier(|_| {});

        let mut c = claims(&issuer);
        c["sub"] = json!("");
        let err = verifier.verify(&key.sign(&c)).await.expect_err("empty sub");
        assert!(matches!(err, VerifyError::MissingSubject), "{err}");
    }

    #[tokio::test]
    async fn shared_secret_and_unsigned_tokens_are_refused() {
        let key = SigningKey::es256("k1");
        let issuer = TestIssuer::start(vec![key.jwk()]).await;
        let verifier = issuer.verifier(|_| {});

        let hs256 = encode(
            &Header::new(Algorithm::HS256),
            &claims(&issuer),
            &EncodingKey::from_secret(b"a shared secret of thirty-two bytes").expect("hmac key"),
        )
        .expect("token");
        let err = verifier.verify(&hs256).await.expect_err("hs256");
        assert!(matches!(err, VerifyError::UnsupportedAlgorithm(_)), "{err}");

        // {"alg":"none"} with an empty signature.
        let unsigned = "eyJhbGciOiJub25lIn0.eyJzdWIiOiJ4In0.";
        assert!(verifier.verify(unsigned).await.is_err());
    }

    #[tokio::test]
    async fn a_key_declared_for_another_algorithm_or_for_encryption_is_not_used() {
        let key = SigningKey::es256("k1");
        let mut wrong_alg = key.jwk();
        wrong_alg["alg"] = json!("ES384");
        let issuer = TestIssuer::start(vec![wrong_alg]).await;
        let verifier = issuer.verifier(|_| {});
        let token = key.sign(&claims(&issuer));
        let err = verifier.verify(&token).await.expect_err("alg mismatch");
        assert!(matches!(err, VerifyError::UnknownKey), "{err}");

        let mut encryption = key.jwk();
        encryption["use"] = json!("enc");
        issuer.set_keys(vec![encryption]);
        let err = verifier.verify(&token).await.expect_err("enc key");
        assert!(matches!(err, VerifyError::UnknownKey), "{err}");
    }

    #[tokio::test]
    async fn without_a_kid_only_an_unambiguous_key_is_used() {
        let one = SigningKey::es256("k1");
        let two = SigningKey::es256("k2");
        let issuer = TestIssuer::start(vec![one.jwk()]).await;
        let verifier = issuer.verifier(|_| {});
        verifier
            .verify(&one.sign_without_kid(&claims(&issuer)))
            .await
            .expect("the only key");

        issuer.set_keys(vec![one.jwk(), two.jwk()]);
        let verifier = issuer.verifier(|_| {});
        let err = verifier
            .verify(&one.sign_without_kid(&claims(&issuer)))
            .await
            .expect_err("ambiguous");
        assert!(matches!(err, VerifyError::UnknownKey), "{err}");
    }

    #[tokio::test]
    async fn a_rotated_key_is_fetched_when_a_token_names_it() {
        let old = SigningKey::es256("old");
        let new = SigningKey::es256("new");
        let issuer = TestIssuer::start(vec![old.jwk()]).await;
        let verifier = issuer.verifier(|_| {});
        verifier
            .verify(&old.sign(&claims(&issuer)))
            .await
            .expect("old key");
        assert_eq!(issuer.fetches(), 1);

        issuer.set_keys(vec![new.jwk()]);
        verifier
            .verify(&new.sign(&claims(&issuer)))
            .await
            .expect("new key");
        assert_eq!(issuer.fetches(), 2);
    }

    #[tokio::test]
    async fn unknown_key_ids_do_not_fetch_more_often_than_the_minimum_interval() {
        let key = SigningKey::es256("k1");
        let stranger = SigningKey::es256("stranger");
        let issuer = TestIssuer::start(vec![key.jwk()]).await;
        let verifier = issuer
            .verifier(|_| {})
            .with_min_fetch_interval(Duration::from_secs(3600));
        verifier.prefetch().await.expect("prefetch");
        assert_eq!(issuer.fetches(), 1);

        for _ in 0..5 {
            let err = verifier
                .verify(&stranger.sign(&claims(&issuer)))
                .await
                .expect_err("unknown key");
            assert!(matches!(err, VerifyError::UnknownKey), "{err}");
        }
        assert_eq!(issuer.fetches(), 1);
    }

    #[tokio::test]
    async fn held_keys_keep_working_while_the_identity_provider_is_down() {
        let key = SigningKey::es256("k1");
        let issuer = TestIssuer::start(vec![key.jwk()]).await;
        let verifier = issuer.verifier(|c| c.jwks_refresh_secs = 0);
        verifier.prefetch().await.expect("prefetch");

        issuer.healthy.store(false, Ordering::SeqCst);
        verifier
            .verify(&key.sign(&claims(&issuer)))
            .await
            .expect("stale keys still verify");
    }

    #[tokio::test]
    async fn no_keys_and_no_identity_provider_is_unavailable_not_rejected() {
        let key = SigningKey::es256("k1");
        let issuer = TestIssuer::start(vec![key.jwk()]).await;
        issuer.healthy.store(false, Ordering::SeqCst);
        let verifier = issuer.verifier(|_| {});

        let err = verifier
            .verify(&key.sign(&claims(&issuer)))
            .await
            .expect_err("nothing to verify with");
        assert!(matches!(err, VerifyError::Unavailable(_)), "{err}");
    }

    #[test]
    fn groups_are_read_from_an_array_a_pointer_or_a_split_string() {
        let claims = json!({
            "groups": ["admin", "dev"],
            "realm_access": { "roles": ["integrator"] },
            "roles": "admin, dev",
            "single": "ops",
            "empty": "",
            "none": [],
            "scope": "openid profile admin",
        });
        let read = |claim: Option<&str>, sep: Option<&str>| groups_from_claims(&claims, claim, sep);

        assert_eq!(
            read(Some("groups"), None),
            Some(vec!["admin".into(), "dev".into()])
        );
        assert_eq!(
            read(Some("/groups"), None),
            Some(vec!["admin".into(), "dev".into()])
        );
        assert_eq!(
            read(Some("/realm_access/roles"), None),
            Some(vec!["integrator".into()])
        );
        assert_eq!(
            read(Some("roles"), Some(",")),
            Some(vec!["admin".into(), "dev".into()])
        );
        assert_eq!(read(Some("roles"), None), Some(vec!["admin, dev".into()]));
        assert_eq!(read(Some("single"), None), Some(vec!["ops".into()]));
        assert_eq!(read(Some("empty"), None), None);
        assert_eq!(read(Some("none"), None), None);
        assert_eq!(read(Some("missing"), None), None);
        assert_eq!(
            read(None, None),
            Some(vec!["openid".into(), "profile".into(), "admin".into()])
        );
        assert_eq!(groups_from_claims(&json!({}), None, None), None);
    }
}
