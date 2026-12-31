//! `auth.required_groups`: an identity from the identity provider holding none
//! of them is refused before any user record is written, in both modes.

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::oidc::TestIssuer;
use common::{TestApp, with_peer};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

const REFUSED: &str = "urn:burst:error:not-in-required-group";
const PASSWORD: &str = "correct horse battery";

async fn send(
    app: &TestApp,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = with_peer(Request::builder(), "127.0.0.1:54321")
        .method(method)
        .uri(uri);
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let request = match body {
        Some(json) => builder
            .header("content-type", "application/json")
            .body(Body::from(json.to_string())),
        None => builder.body(Body::empty()),
    }
    .expect("request");
    let response = app.router.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// `GET /api/users/me` through the gateway, as `external_id` with `groups`.
async fn me_behind_gateway(
    app: &TestApp,
    external_id: &str,
    groups: Option<&str>,
) -> (StatusCode, Value) {
    let claims = json!({ "sub": external_id, "preferred_username": external_id }).to_string();
    let mut headers = vec![("x-auth-consumer", external_id), ("x-auth-claims", &claims)];
    if let Some(groups) = groups {
        headers.push(("x-auth-consumer-groups", groups));
    }
    send(app, "GET", "/api/users/me", &headers, None).await
}

async fn bearer_me(app: &TestApp, token: &str) -> (StatusCode, Value) {
    let authorization = format!("Bearer {token}");
    send(
        app,
        "GET",
        "/api/users/me",
        &[("authorization", &authorization)],
        None,
    )
    .await
}

async fn user_count(pool: &PgPool, external_id: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM users WHERE external_id = $1")
        .bind(external_id)
        .fetch_one(pool)
        .await
        .expect("count")
}

// ── Behind the gateway (trusted-headers) ─────────────────────────────────────

#[sqlx::test(migrations = "../../migrations")]
async fn an_identity_without_a_required_group_is_refused_and_not_provisioned(pool: PgPool) {
    let app = TestApp::new(pool.clone()).with_required_groups(&["chat-users"]);

    let (status, body) = me_behind_gateway(&app, "dave", Some("dev, ops")).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["type"], REFUSED);
    assert_eq!(user_count(&pool, "dave").await, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_identity_that_says_nothing_about_groups_is_refused(pool: PgPool) {
    let app = TestApp::new(pool.clone()).with_required_groups(&["chat-users"]);

    let (status, body) = me_behind_gateway(&app, "erin", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["type"], REFUSED);
    assert_eq!(user_count(&pool, "erin").await, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_identity_holding_a_required_group_is_provisioned(pool: PgPool) {
    let app = TestApp::new(pool).with_required_groups(&["chat-users", "chat-admins"]);

    let (status, body) = me_behind_gateway(&app, "frank", Some("dev, chat-admins")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["username"], "frank");
}

/// Leaving the required groups refuses a known user without touching their
/// record: the stored role is not rewritten from the refused identity.
#[sqlx::test(migrations = "../../migrations")]
async fn a_user_who_leaves_the_required_groups_is_refused_and_kept(pool: PgPool) {
    let app = TestApp::new(pool.clone()).with_required_groups(&["chat-users"]);
    let (status, _) = me_behind_gateway(&app, "grace", Some("chat-users, admin")).await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = me_behind_gateway(&app, "grace", Some("dev")).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["type"], REFUSED);
    let role: String = sqlx::query_scalar("SELECT role FROM users WHERE external_id = $1")
        .bind("grace")
        .fetch_one(&pool)
        .await
        .expect("role");
    assert_eq!(role, "admin");
}

#[sqlx::test(migrations = "../../migrations")]
async fn no_required_group_admits_every_identity(pool: PgPool) {
    let app = TestApp::new(pool);

    let (status, body) = me_behind_gateway(&app, "heidi", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

// ── Standalone (oidc) ────────────────────────────────────────────────────────

#[sqlx::test(migrations = "../../migrations")]
async fn a_token_is_refused_without_a_required_group_and_admitted_with_one(pool: PgPool) {
    let issuer = TestIssuer::start().await;
    let app = TestApp::new_oidc(pool.clone(), &issuer, |c| {
        c.groups_claim = Some("roles".into())
    })
    .with_required_groups(&["chat-users"]);

    let mut claims = issuer.claims("oidc-ivan");
    claims["roles"] = json!(["dev"]);
    let (status, body) = bearer_me(&app, &issuer.sign(&claims)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["type"], REFUSED);
    assert_eq!(user_count(&pool, "oidc-ivan").await, 0);

    // A token without the claim holds none of the groups.
    let (status, body) = bearer_me(&app, &issuer.sign(&issuer.claims("oidc-ivan"))).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");

    claims["roles"] = json!(["dev", "chat-users"]);
    let (status, body) = bearer_me(&app, &issuer.sign(&claims)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// Burst accounts are Burst's to admit: the identity provider's groups do not
/// apply to them.
#[sqlx::test(migrations = "../../migrations")]
async fn a_burst_account_is_not_checked(pool: PgPool) {
    let app = TestApp::new_standalone(pool.clone())
        .with_local_accounts(|_| {})
        .await
        .with_required_groups(&["chat-users"]);
    common::seed_user_with_password(&pool, "judy", PASSWORD).await;

    let (status, signed_in) = send(
        &app,
        "POST",
        "/api/auth/login",
        &[],
        Some(json!({ "username": "judy", "password": PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{signed_in}");
    let token = signed_in["accessToken"].as_str().expect("access token");

    let (status, body) = bearer_me(&app, token).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["username"], "judy");
}
