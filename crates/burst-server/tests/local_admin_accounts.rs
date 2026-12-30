//! An admin creates Burst accounts with a password (ADR-015).

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::{TestApp, with_peer};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

const PASSWORD: &str = "correct horse battery";
const NEW_PASSWORD: &str = "a different horse battery";

async fn send(
    app: &TestApp,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = with_peer(Request::builder(), "127.0.0.1:54321")
        .method(method)
        .uri(uri);
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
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

/// A Burst account: a password, and no identity provider's subject.
async fn account(pool: &PgPool, username: &str, role: &str) -> Uuid {
    let user = common::seed_user_with_password(pool, username, PASSWORD).await;
    sqlx::query("UPDATE users SET external_id = NULL, role = $2 WHERE id = $1")
        .bind(user.id)
        .bind(role)
        .execute(pool)
        .await
        .expect("a Burst account");
    user.id
}

/// The access token of a sign-in.
async fn sign_in(app: &TestApp, login: &str, password: &str) -> Option<String> {
    let (status, body) = send(
        app,
        "POST",
        "/api/auth/login",
        None,
        Some(json!({ "username": login, "password": password })),
    )
    .await;
    (status == StatusCode::OK).then(|| body["accessToken"].as_str().expect("access").to_string())
}

async fn standalone(pool: &PgPool) -> TestApp {
    TestApp::new_standalone(pool.clone())
        .with_local_accounts(|_| {})
        .await
}

async fn users(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(pool)
        .await
        .expect("count")
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_admin_creates_an_account_that_signs_in(pool: PgPool) {
    let app = standalone(&pool).await;
    let root = account(&pool, "root", "admin").await;
    let admin = sign_in(&app, "root", PASSWORD).await.expect("admin");

    let (status, body) = send(
        &app,
        "POST",
        "/api/admin/users",
        Some(&admin),
        Some(json!({
            "username": "dana",
            "password": NEW_PASSWORD,
            "role": "moderator",
            "displayName": "Dana Scully",
            "email": "dana@example.org",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["username"], "dana");
    assert_eq!(body["displayName"], "Dana Scully");
    assert_eq!(body["email"], "dana@example.org");
    assert_eq!(body["role"], "moderator");
    assert!(body.get("password").is_none() && body.get("passwordHash").is_none());

    let token = sign_in(&app, "dana", NEW_PASSWORD)
        .await
        .expect("she signs in with her username");
    let (status, me) = send(&app, "GET", "/api/users/me", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["role"], "moderator");
    assert!(
        sign_in(&app, "dana@example.org", NEW_PASSWORD)
            .await
            .is_some(),
        "and with her email address"
    );

    let id = burst_core::id::parse_prefixed_id(body["id"].as_str().expect("id"), "usr_")
        .expect("a user ID");
    let (actor, action, metadata): (Uuid, String, Value) = sqlx::query_as(
        "SELECT user_id, action, metadata FROM audit_log WHERE target_id = $1 AND action = 'user.created'",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .expect("an audit entry");
    assert_eq!(actor, root, "the admin created it");
    assert_eq!(action, "user.created");
    assert_eq!(metadata, json!({ "role": "moderator", "via": "admin" }));
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_new_account_is_a_member_unless_a_role_is_given(pool: PgPool) {
    let app = standalone(&pool).await;
    account(&pool, "root", "admin").await;
    let admin = sign_in(&app, "root", PASSWORD).await.expect("admin");

    let (status, body) = send(
        &app,
        "POST",
        "/api/admin/users",
        Some(&admin),
        Some(json!({ "username": "erin", "password": NEW_PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["role"], "member");
    assert_eq!(body["displayName"], "erin");

    let (status, body) = send(
        &app,
        "POST",
        "/api/admin/users",
        Some(&admin),
        Some(json!({ "username": "grace", "password": NEW_PASSWORD, "role": "admin" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["role"], "admin", "an admin can create another admin");
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_new_account_follows_the_account_rules(pool: PgPool) {
    let app = standalone(&pool).await;
    account(&pool, "root", "admin").await;
    let admin = sign_in(&app, "root", PASSWORD).await.expect("admin");
    let (status, _) = send(
        &app,
        "POST",
        "/api/admin/users",
        Some(&admin),
        Some(json!({ "username": "dana", "password": NEW_PASSWORD, "email": "dana@example.org" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let before = users(&pool).await;

    for (body, expected) in [
        (
            json!({ "username": "Dana", "password": NEW_PASSWORD }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "username": "erin", "password": "too short" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "username": "erin", "password": NEW_PASSWORD, "role": "owner" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "username": "erin", "password": NEW_PASSWORD, "email": "erin" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "username": "dana", "password": NEW_PASSWORD }),
            StatusCode::CONFLICT,
        ),
        (
            json!({ "username": "erin", "password": NEW_PASSWORD, "email": "dana@example.org" }),
            StatusCode::CONFLICT,
        ),
    ] {
        let (status, reply) = send(
            &app,
            "POST",
            "/api/admin/users",
            Some(&admin),
            Some(body.clone()),
        )
        .await;
        assert_eq!(status, expected, "{body} answered {reply}");
    }
    assert_eq!(users(&pool).await, before, "no account was created");
}

#[sqlx::test(migrations = "../../migrations")]
async fn only_an_admin_creates_an_account(pool: PgPool) {
    let app = standalone(&pool).await;
    account(&pool, "mallory", "moderator").await;
    let moderator = sign_in(&app, "mallory", PASSWORD).await.expect("moderator");
    let before = users(&pool).await;

    let body = json!({ "username": "eve", "password": NEW_PASSWORD, "role": "admin" });
    let (status, _) = send(
        &app,
        "POST",
        "/api/admin/users",
        Some(&moderator),
        Some(body.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = send(&app, "POST", "/api/admin/users", None, Some(body)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(users(&pool).await, before);
    assert!(sign_in(&app, "eve", NEW_PASSWORD).await.is_none());
}
