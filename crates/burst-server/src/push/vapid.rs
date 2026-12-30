//! Burst's identity toward push services (RFC 8292): a P-256 key whose public
//! half browsers subscribe with, and the `vapid` authorization it signs.

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde::Serialize;

/// How long an authorization holds; RFC 8292 allows at most 24 hours.
const TOKEN_TTL_SECS: i64 = 12 * 60 * 60;

pub struct VapidKey {
    encoding: EncodingKey,
    /// The uncompressed public point, base64url: the `applicationServerKey`
    /// browsers subscribe with and the `k` of each authorization.
    public_key: String,
}

#[derive(Serialize)]
struct Claims<'a> {
    aud: &'a str,
    exp: i64,
    sub: &'a str,
}

impl VapidKey {
    /// A new key, as PKCS #8 DER.
    pub fn generate() -> Result<Vec<u8>, String> {
        EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new())
            .map(|pkcs8| pkcs8.as_ref().to_vec())
            .map_err(|_| "cannot generate a VAPID key".to_string())
    }

    pub fn from_pkcs8(pkcs8: &[u8]) -> Result<Self, String> {
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8)
            .map_err(|e| format!("the VAPID key is not a P-256 key: {e}"))?;
        Ok(Self {
            encoding: EncodingKey::from_ec_der(pkcs8),
            public_key: URL_SAFE_NO_PAD.encode(pair.public_key().as_ref()),
        })
    }

    pub fn public_key(&self) -> &str {
        &self.public_key
    }

    /// The `Authorization` header for a push to `endpoint`, naming `contact`,
    /// valid from `now` (seconds since the epoch).
    pub fn authorization(
        &self,
        endpoint: &reqwest::Url,
        contact: &str,
        now: i64,
    ) -> Result<String, String> {
        let audience = endpoint.origin().ascii_serialization();
        let claims = Claims {
            aud: &audience,
            exp: now + TOKEN_TTL_SECS,
            sub: contact,
        };
        let token = jsonwebtoken::encode(&Header::new(Algorithm::ES256), &claims, &self.encoding)
            .map_err(|e| format!("cannot sign the VAPID token: {e}"))?;
        Ok(format!("vapid t={token}, k={}", self.public_key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::{DecodingKey, Validation};

    #[derive(serde::Deserialize)]
    struct Read {
        aud: String,
        exp: i64,
        sub: String,
    }

    #[test]
    fn the_authorization_is_a_token_the_public_key_verifies() {
        let key = VapidKey::from_pkcs8(&VapidKey::generate().expect("key")).expect("load");
        let endpoint =
            reqwest::Url::parse("https://fcm.googleapis.com/fcm/send/abc:def").expect("url");
        let now = jiff::Timestamp::now().as_second();
        let header = key
            .authorization(&endpoint, "mailto:ops@example.com", now)
            .expect("authorization");

        let rest = header.strip_prefix("vapid t=").expect("scheme");
        let (token, k) = rest.split_once(", k=").expect("k");
        assert_eq!(k, key.public_key());

        let point = URL_SAFE_NO_PAD.decode(k).expect("base64url");
        assert_eq!(
            (point.len(), point[0]),
            (65, 0x04),
            "an uncompressed P-256 point"
        );
        let (x, y) = (
            URL_SAFE_NO_PAD.encode(&point[1..33]),
            URL_SAFE_NO_PAD.encode(&point[33..]),
        );
        let decoding = DecodingKey::from_ec_components(&x, &y).expect("decoding key");
        let mut validation = Validation::new(Algorithm::ES256);
        validation.set_audience(&["https://fcm.googleapis.com"]);
        let claims = jsonwebtoken::decode::<Read>(token, &decoding, &validation)
            .expect("verifies")
            .claims;
        assert_eq!(claims.aud, "https://fcm.googleapis.com");
        assert_eq!(claims.sub, "mailto:ops@example.com");
        assert_eq!(claims.exp, now + 12 * 60 * 60);
    }

    #[test]
    fn the_audience_is_the_endpoint_origin_with_its_port() {
        let key = VapidKey::from_pkcs8(&VapidKey::generate().expect("key")).expect("load");
        let endpoint = reqwest::Url::parse("http://127.0.0.1:4100/push/1").expect("url");
        let header = key
            .authorization(&endpoint, "https://chat.example.com", 0)
            .expect("auth");
        let token = header
            .strip_prefix("vapid t=")
            .and_then(|r| r.split(", k=").next())
            .expect("t");
        let payload = token.split('.').nth(1).expect("payload");
        let claims: serde_json::Value =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload).expect("b64")).expect("json");
        assert_eq!(claims["aud"], "http://127.0.0.1:4100");
    }

    #[test]
    fn a_key_that_is_not_p256_is_refused() {
        assert!(VapidKey::from_pkcs8(b"not a key").is_err());
    }
}
