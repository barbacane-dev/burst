//! `oidc` mode (ADR-014): Burst verifies bearer tokens itself, provisions and
//! syncs users from their claims, and ignores gateway identity headers.

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::oidc::TestIssuer;
use common::{TestApp, with_peer};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

/// GET `uri` with the given headers, from the peer the gateway tier trusts.
async fn get(app: &TestApp, uri: &str, headers: &[(&str, &str)]) -> (StatusCode, Value) {
    let mut builder = with_peer(Request::builder(), "127.0.0.1:54321").uri(uri);
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let response = app
        .router
        .clone()
        .oneshot(builder.body(Body::empty()).expect("request"))
        .await
        .expect("response");
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn me(app: &TestApp, token: &str) -> (StatusCode, Value) {
    get(
        app,
        "/api/users/me",
        &[("authorization", &format!("Bearer {token}"))],
    )
    .await
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_bearer_token_provisions_the_user_from_its_claims(pool: PgPool) {
    let issuer = TestIssuer::start().await;
    let app = TestApp::new_oidc(pool, &issuer, |c| c.groups_claim = Some("roles".into()));
    let mut claims = issuer.claims("oidc-alice");
    claims["preferred_username"] = json!("alice");
    claims["name"] = json!("Alice Smith");
    claims["email"] = json!("alice@example.com");
    claims["roles"] = json!(["integrator"]);

    let (status, user) = me(&app, &issuer.sign(&claims)).await;
    assert_eq!(status, StatusCode::OK, "{user}");
    assert_eq!(user["username"], "alice");
    assert_eq!(user["displayName"], "Alice Smith");
    assert_eq!(user["email"], "alice@example.com");
    assert_eq!(user["role"], "integrator");
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_later_token_brings_the_profile_and_role_up_to_date(pool: PgPool) {
    let issuer = TestIssuer::start().await;
    let app = TestApp::new_oidc(pool, &issuer, |c| c.groups_claim = Some("roles".into()));
    let mut claims = issuer.claims("oidc-bob");
    claims["name"] = json!("Bob");
    claims["roles"] = json!(["integrator"]);
    let (status, _) = me(&app, &issuer.sign(&claims)).await;
    assert_eq!(status, StatusCode::OK);

    claims["name"] = json!("Robert");
    claims["roles"] = json!(["admin"]);
    let (status, user) = me(&app, &issuer.sign(&claims)).await;
    assert_eq!(status, StatusCode::OK, "{user}");
    assert_eq!(user["displayName"], "Robert");
    assert_eq!(user["role"], "admin");
}

/// A token without the groups claim says nothing about the role, so a role an
/// admin set stands.
#[sqlx::test(migrations = "../../migrations")]
async fn a_token_without_groups_leaves_the_stored_role(pool: PgPool) {
    let issuer = TestIssuer::start().await;
    let app = TestApp::new_oidc(pool, &issuer, |c| c.groups_claim = Some("roles".into()));
    let mut claims = issuer.claims("oidc-carol");
    claims["roles"] = json!(["admin"]);
    me(&app, &issuer.sign(&claims)).await;

    let claims = issuer.claims("oidc-carol");
    let (status, user) = me(&app, &issuer.sign(&claims)).await;
    assert_eq!(status, StatusCode::OK, "{user}");
    assert_eq!(user["role"], "admin");
}

#[sqlx::test(migrations = "../../migrations")]
async fn gateway_identity_headers_are_ignored(pool: PgPool) {
    let issuer = TestIssuer::start().await;
    let app = TestApp::new_oidc(pool, &issuer, |_| {});

    let (status, _) = get(
        &app,
        "/api/users/me",
        &[
            ("x-auth-consumer", "mallory"),
            ("x-auth-consumer-groups", "admin"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_missing_malformed_or_foreign_token_is_unauthorized(pool: PgPool) {
    let issuer = TestIssuer::start().await;
    let stranger = TestIssuer::start().await;
    let app = TestApp::new_oidc(pool, &issuer, |_| {});

    let (status, _) = get(&app, "/api/users/me", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = me(&app, "not-a-token").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Signed by another issuer's key, though it claims this issuer.
    let forged = stranger.sign(&issuer.claims("oidc-dave"));
    let (status, _) = me(&app, &forged).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let mut expired = issuer.claims("oidc-dave");
    expired["exp"] = json!(jiff::Timestamp::now().as_second() - 3600);
    let (status, _) = me(&app, &issuer.sign(&expired)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

/// A browser cannot set headers on a WebSocket upgrade, so `/ws` takes the
/// token as `access_token` (RFC 6750 §2.3).
#[sqlx::test(migrations = "../../migrations")]
async fn the_websocket_takes_the_token_as_access_token(pool: PgPool) {
    let issuer = TestIssuer::start().await;
    let app = TestApp::new_oidc(pool, &issuer, |_| {});
    let addr = app.serve().await;
    let token = issuer.sign(&issuer.claims("oidc-erin"));

    let opened =
        tokio_tungstenite::connect_async(format!("ws://{addr}/ws?access_token={token}")).await;
    assert!(opened.is_ok(), "{:?}", opened.err());

    let refused = tokio_tungstenite::connect_async(format!("ws://{addr}/ws")).await;
    match refused {
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        }
        other => panic!("expected a 401 handshake, got {other:?}"),
    }
}

/// An `<img>` or a download link cannot send a header, so the routes they load
/// take `?access_token=`, as the gateway allows on the same operations. Every
/// other route refuses a token in the URL.
#[sqlx::test(migrations = "../../migrations")]
async fn only_the_header_less_routes_take_a_token_in_the_url(pool: PgPool) {
    let issuer = TestIssuer::start().await;
    let app = TestApp::new_oidc(pool, &issuer, |_| {});
    let token = issuer.sign(&issuer.claims("oidc-frank"));
    let missing = uuid::Uuid::nil();

    // Authenticated, so the answer is about the resource, not the caller.
    let (status, _) = get(
        &app,
        &format!("/api/emojis/{missing}/image?access_token={token}"),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = get(
        &app,
        &format!("/api/attachments/att_{missing}?access_token={token}"),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = get(&app, &format!("/api/users/me?access_token={token}"), &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
