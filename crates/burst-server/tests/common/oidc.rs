//! An identity provider for `oidc` mode tests: a discovery document and an
//! ES256 key set on a loopback port, and tokens signed with that key.

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use axum::routing::get;
use jsonwebtoken::jwk::Jwk;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde_json::{Value, json};

/// The audience `TestApp::new_oidc` requires.
pub const AUDIENCE: &str = "burst";

pub struct TestIssuer {
    pub url: String,
    key: EncodingKey,
}

impl TestIssuer {
    pub async fn start() -> Self {
        let pkcs8 =
            EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new())
                .expect("signing key");
        let key = EncodingKey::from_ec_der(pkcs8.as_ref());
        let mut jwk =
            serde_json::to_value(Jwk::from_encoding_key(&key, Algorithm::ES256).expect("jwk"))
                .expect("json");
        jwk["kid"] = json!("test-key");
        jwk["use"] = json!("sig");

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let url = format!("http://{}", listener.local_addr().expect("addr"));
        let discovery = json!({ "issuer": url, "jwks_uri": format!("{url}/jwks") });
        let jwks = json!({ "keys": [jwk] });
        let app = axum::Router::new()
            .route(
                "/.well-known/openid-configuration",
                get(move || std::future::ready(axum::Json(discovery.clone()))),
            )
            .route(
                "/jwks",
                get(move || std::future::ready(axum::Json(jwks.clone()))),
            );
        tokio::spawn(async move { axum::serve(listener, app).await });
        Self { url, key }
    }

    /// Claims for `sub` that the test app accepts as they are.
    pub fn claims(&self, sub: &str) -> Value {
        json!({
            "iss": self.url,
            "sub": sub,
            "aud": AUDIENCE,
            "exp": jiff::Timestamp::now().as_second() + 300,
        })
    }

    pub fn sign(&self, claims: &Value) -> String {
        let mut header = Header::new(Algorithm::ES256);
        header.kid = Some("test-key".into());
        encode(&header, claims, &self.key).expect("token")
    }
}
