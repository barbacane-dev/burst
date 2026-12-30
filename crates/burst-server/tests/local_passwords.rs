//! An admin's password reset, and deactivation, end a Burst account's
//! sessions (ADR-015).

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

/// The access and refresh tokens of a sign-in.
async fn sign_in(app: &TestApp, username: &str, password: &str) -> Option<(String, String)> {
    let (status, body) = send(
        app,
        "POST",
        "/api/auth/login",
        None,
        Some(json!({ "username": username, "password": password })),
    )
    .await;
    (status == StatusCode::OK).then(|| {
        (
            body["accessToken"].as_str().expect("access").to_string(),
            body["refreshToken"].as_str().expect("refresh").to_string(),
        )
    })
}

async fn refreshes(app: &TestApp, refresh_token: &str) -> bool {
    let (status, _) = send(
        app,
        "POST",
        "/api/auth/refresh",
        None,
        Some(json!({ "refreshToken": refresh_token })),
    )
    .await;
    status == StatusCode::OK
}

async fn authenticates(app: &TestApp, access_token: &str) -> bool {
    send(app, "GET", "/api/users/me", Some(access_token), None)
        .await
        .0
        == StatusCode::OK
}

async fn standalone(pool: &PgPool) -> TestApp {
    TestApp::new_standalone(pool.clone())
        .with_local_accounts(|_| {})
        .await
}

fn password_uri(user: Uuid) -> String {
    format!(
        "/api/admin/users/{}/password",
        burst_core::id::format_user_id(user)
    )
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_admin_resets_a_password_and_ends_the_users_sessions(pool: PgPool) {
    let app = standalone(&pool).await;
    account(&pool, "root", "admin").await;
    let erin = account(&pool, "erin", "member").await;
    let (admin, _) = sign_in(&app, "root", PASSWORD).await.expect("admin");
    let (access, refresh) = sign_in(&app, "erin", PASSWORD).await.expect("erin");

    let (status, body) = send(
        &app,
        "PUT",
        &password_uri(erin),
        Some(&admin),
        Some(json!({ "password": NEW_PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");

    assert!(
        !authenticates(&app, &access).await,
        "her access token stops at once"
    );
    assert!(!refreshes(&app, &refresh).await, "her session is over");
    assert!(
        sign_in(&app, "erin", PASSWORD).await.is_none(),
        "the old password"
    );
    assert!(
        sign_in(&app, "erin", NEW_PASSWORD).await.is_some(),
        "the new password"
    );

    let (action, metadata): (String, Option<Value>) =
        sqlx::query_as("SELECT action, metadata FROM audit_log WHERE target_id = $1")
            .bind(erin)
            .fetch_one(&pool)
            .await
            .expect("an audit entry");
    assert_eq!(action, "user.password_reset");
    assert_eq!(metadata, None, "no trace of the password");
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_password_reset_follows_the_password_rules(pool: PgPool) {
    let app = standalone(&pool).await;
    account(&pool, "root", "admin").await;
    let erin = account(&pool, "erin", "member").await;
    let (admin, _) = sign_in(&app, "root", PASSWORD).await.expect("admin");
    let (_, refresh) = sign_in(&app, "erin", PASSWORD).await.expect("erin");

    let (status, body) = send(
        &app,
        "PUT",
        &password_uri(erin),
        Some(&admin),
        Some(json!({ "password": "too short" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(refreshes(&app, &refresh).await, "nothing changed");
    assert!(sign_in(&app, "erin", PASSWORD).await.is_some());
}

#[sqlx::test(migrations = "../../migrations")]
async fn bots_and_identity_provider_accounts_take_no_password(pool: PgPool) {
    let app = standalone(&pool).await;
    account(&pool, "root", "admin").await;
    let (admin, _) = sign_in(&app, "root", PASSWORD).await.expect("admin");
    let bot = common::seed_user(&pool, "deploy-bot").await;
    sqlx::query("UPDATE users SET is_bot = TRUE WHERE id = $1")
        .bind(bot.id)
        .execute(&pool)
        .await
        .expect("a bot");
    let sso = common::seed_user(&pool, "frank").await;
    assert!(sso.external_id.is_some());

    let body = json!({ "password": NEW_PASSWORD });
    let (status, _) = send(
        &app,
        "PUT",
        &password_uri(bot.id),
        Some(&admin),
        Some(body.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, reply) = send(&app, "PUT", &password_uri(sso.id), Some(&admin), Some(body)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{reply}");
    let hashes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM users WHERE id = ANY($1) AND password_hash IS NOT NULL",
    )
    .bind(vec![bot.id, sso.id])
    .fetch_one(&pool)
    .await
    .expect("count");
    assert_eq!(hashes, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn only_an_admin_resets_a_password(pool: PgPool) {
    let app = standalone(&pool).await;
    let root = account(&pool, "root", "admin").await;
    account(&pool, "mallory", "member").await;
    let (member, _) = sign_in(&app, "mallory", PASSWORD).await.expect("member");
    let (admin, _) = sign_in(&app, "root", PASSWORD).await.expect("admin");

    let body = json!({ "password": NEW_PASSWORD });
    let (status, _) = send(
        &app,
        "PUT",
        &password_uri(root),
        Some(&member),
        Some(body.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(sign_in(&app, "root", PASSWORD).await.is_some(), "unchanged");

    let (status, _) = send(
        &app,
        "PUT",
        &password_uri(Uuid::now_v7()),
        Some(&admin),
        Some(body),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "../../migrations")]
async fn reactivating_an_account_does_not_bring_its_sessions_back(pool: PgPool) {
    let app = standalone(&pool).await;
    account(&pool, "root", "admin").await;
    let erin = account(&pool, "erin", "member").await;
    let (admin, _) = sign_in(&app, "root", PASSWORD).await.expect("admin");
    let (access, refresh) = sign_in(&app, "erin", PASSWORD).await.expect("erin");
    let uri = format!("/api/admin/users/{}", burst_core::id::format_user_id(erin));

    let (status, _) = send(
        &app,
        "PATCH",
        &uri,
        Some(&admin),
        Some(json!({ "deactivated": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(
        &app,
        "PATCH",
        &uri,
        Some(&admin),
        Some(json!({ "deactivated": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    assert!(!authenticates(&app, &access).await);
    assert!(!refreshes(&app, &refresh).await);
    assert!(
        sign_in(&app, "erin", PASSWORD).await.is_some(),
        "she signs in again"
    );
}

// ── A user's own change ──────────────────────────────────────────────────────

async fn change(
    app: &TestApp,
    access_token: &str,
    current: &str,
    new: &str,
) -> (StatusCode, Value) {
    send(
        app,
        "PUT",
        "/api/users/me/password",
        Some(access_token),
        Some(json!({ "currentPassword": current, "newPassword": new })),
    )
    .await
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_user_changes_their_password_and_their_other_sessions_end(pool: PgPool) {
    let app = standalone(&pool).await;
    let alice = account(&pool, "alice", "member").await;
    let (here, here_refresh) = sign_in(&app, "alice", PASSWORD).await.expect("here");
    let (elsewhere, elsewhere_refresh) = sign_in(&app, "alice", PASSWORD).await.expect("there");

    let (status, body) = change(&app, &here, PASSWORD, NEW_PASSWORD).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");

    assert!(authenticates(&app, &here).await, "the session it came from");
    assert!(refreshes(&app, &here_refresh).await);
    assert!(!authenticates(&app, &elsewhere).await, "the others end");
    assert!(!refreshes(&app, &elsewhere_refresh).await);
    assert!(sign_in(&app, "alice", PASSWORD).await.is_none());
    assert!(sign_in(&app, "alice", NEW_PASSWORD).await.is_some());

    let action: String =
        sqlx::query_scalar("SELECT action FROM audit_log WHERE target_id = $1 AND user_id = $1")
            .bind(alice)
            .fetch_one(&pool)
            .await
            .expect("audit entry");
    assert_eq!(action, "user.password_changed");
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_wrong_current_password_is_refused_and_counts_as_a_failed_sign_in(pool: PgPool) {
    let app = TestApp::new_standalone(pool.clone())
        .with_local_accounts(|local| local.max_failed_logins = 2)
        .await;
    account(&pool, "alice", "member").await;
    let (token, _) = sign_in(&app, "alice", PASSWORD).await.expect("signed in");

    for _ in 0..2 {
        let (status, body) = change(&app, &token, "not the password", NEW_PASSWORD).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "not 401: the token is fine");
        assert_eq!(body["detail"], "The current password is wrong");
    }
    let (status, _) = change(&app, &token, PASSWORD, NEW_PASSWORD).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert!(
        sign_in(&app, "alice", PASSWORD).await.is_none(),
        "the account's sign-ins wait too"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_new_password_meets_the_rules_and_only_burst_accounts_take_one(pool: PgPool) {
    let app = standalone(&pool).await;
    account(&pool, "alice", "member").await;
    let (token, _) = sign_in(&app, "alice", PASSWORD).await.expect("signed in");
    let (status, _) = change(&app, &token, PASSWORD, "too short").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        sign_in(&app, "alice", PASSWORD).await.is_some(),
        "unchanged"
    );

    // An identity provider's account, signed in through the gateway.
    let gateway = TestApp::new(pool.clone()).with_local_accounts(|_| {}).await;
    let provisioned = common::seed_user(&pool, "bob").await;
    let (status, _) = gateway
        .put_json(
            "/api/users/me/password",
            provisioned.external_id.as_deref().expect("subject"),
            json!({ "currentPassword": PASSWORD, "newPassword": NEW_PASSWORD }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
}
