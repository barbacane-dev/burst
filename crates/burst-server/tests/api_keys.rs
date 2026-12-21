//! API keys (ADR-017): issued to bots, checked by Burst in either mode, acting
//! with the bot's role, shown once, and named in the audit log.

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::TestApp;
use common::oidc::TestIssuer;
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

fn id(username: &str) -> String {
    format!("{username}@test.example")
}

/// A request carrying `key` and nothing else: no gateway headers, and from a
/// peer outside `trusted_proxies`.
async fn with_key(
    app: &TestApp,
    method: &str,
    uri: &str,
    key: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = common::with_peer(Request::builder(), "203.0.113.9:40000")
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {key}"));
    let body = match body {
        Some(json) => {
            builder = builder.header("content-type", "application/json");
            Body::from(serde_json::to_vec(&json).expect("json"))
        }
        None => Body::empty(),
    };
    let response = app
        .router
        .clone()
        .oneshot(builder.body(body).expect("request"))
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

/// A bot with `role`, and a key issued to it, as `root` the admin does it.
async fn bot_with_key(app: &TestApp, username: &str, role: &str) -> (String, Value) {
    let (status, bot) = app
        .post(
            "/api/admin/bots",
            &id("root"),
            json!({ "username": username, "displayName": username }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{bot}");
    let bot_id = bot["id"].as_str().expect("bot id").to_string();
    if role != "member" {
        let (status, body) = app
            .patch(
                &format!("/api/admin/users/{bot_id}"),
                &id("root"),
                json!({ "role": role }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let (status, key) = app
        .post(
            &format!("/api/admin/bots/{bot_id}/keys"),
            &id("root"),
            json!({ "name": "ci" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{key}");
    (bot_id, key)
}

fn secret(key: &Value) -> &str {
    key["secret"].as_str().expect("secret")
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_key_acts_as_its_bot_with_the_bots_role(pool: PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    let (_, admin_key) = bot_with_key(&app, "tofu", "admin").await;
    let (_, member_key) = bot_with_key(&app, "greeter", "member").await;

    let (status, me) = with_key(&app, "GET", "/api/users/me", secret(&admin_key), None).await;
    assert_eq!(status, StatusCode::OK, "{me}");
    assert_eq!(me["username"], "tofu");

    let (status, _) = with_key(&app, "GET", "/api/admin/users", secret(&admin_key), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = with_key(&app, "GET", "/api/admin/users", secret(&member_key), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

/// The key is Burst's own credential, so it also holds where Burst verifies
/// identity provider tokens itself.
#[sqlx::test(migrations = "../../migrations")]
async fn a_key_holds_in_oidc_mode_too(pool: PgPool) {
    let issuer = TestIssuer::start().await;
    let gateway = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    let (_, key) = bot_with_key(&gateway, "tofu", "admin").await;

    let standalone = TestApp::new_oidc(pool, &issuer, |_| {});
    let (status, me) = with_key(&standalone, "GET", "/api/users/me", secret(&key), None).await;
    assert_eq!(status, StatusCode::OK, "{me}");
    assert_eq!(me["username"], "tofu");
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_key_itself_is_shown_once(pool: PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    let (bot_id, key) = bot_with_key(&app, "tofu", "admin").await;
    let key_id = key["id"].as_str().expect("key id");
    assert!(secret(&key).starts_with(key["prefix"].as_str().expect("prefix")));

    let (status, list) = app
        .get(&format!("/api/admin/bots/{bot_id}/keys"), &id("root"))
        .await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list["items"].as_array().expect("items").len(), 1);
    assert!(!list.to_string().contains(secret(&key)), "{list}");

    let (status, one) = app
        .get(
            &format!("/api/admin/bots/{bot_id}/keys/{key_id}"),
            &id("root"),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{one}");
    assert_eq!(one["name"], "ci");
    assert!(one.get("secret").is_none(), "{one}");
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_revoked_or_expired_key_or_one_whose_bot_is_gone_is_refused(pool: PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;

    let (bot_id, key) = bot_with_key(&app, "revoked", "admin").await;
    let key_id = key["id"].as_str().expect("key id");
    let (status, _) = app
        .delete(
            &format!("/api/admin/bots/{bot_id}/keys/{key_id}"),
            &id("root"),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = with_key(&app, "GET", "/api/users/me", secret(&key), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = app
        .get(
            &format!("/api/admin/bots/{bot_id}/keys/{key_id}"),
            &id("root"),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (_, key) = bot_with_key(&app, "expired", "admin").await;
    sqlx::query("UPDATE api_keys SET expires_at = now() - interval '1 minute' WHERE prefix = $1")
        .bind(key["prefix"].as_str().expect("prefix"))
        .execute(&pool)
        .await
        .expect("expire");
    let (status, _) = with_key(&app, "GET", "/api/users/me", secret(&key), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (bot_id, key) = bot_with_key(&app, "retired", "admin").await;
    let (status, _) = app
        .delete(&format!("/api/admin/bots/{bot_id}"), &id("root"))
        .await;
    assert!(status.is_success(), "{status}");
    let (status, _) = with_key(&app, "GET", "/api/users/me", secret(&key), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let unknown = format!("burst_{}", "0".repeat(64));
    let (status, _) = with_key(&app, "GET", "/api/users/me", &unknown, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = "../../migrations")]
async fn only_admins_issue_keys_and_only_to_bots(pool: PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    common::seed_user_with_role(&pool, "ingrid", "integrator").await;
    let alice = common::seed_user(&pool, "alice").await;
    let (bot_id, _) = bot_with_key(&app, "tofu", "member").await;

    let (status, _) = app
        .post(
            &format!("/api/admin/bots/{bot_id}/keys"),
            &id("ingrid"),
            json!({ "name": "mine" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let person = burst_core::id::format_user_id(alice.id);
    let (status, _) = app
        .post(
            &format!("/api/admin/bots/{person}/keys"),
            &id("root"),
            json!({ "name": "nope" }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = app
        .post(
            &format!("/api/admin/bots/{bot_id}/keys"),
            &id("root"),
            json!({ "name": "stale", "expiresAt": "2020-01-01T00:00:00Z" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_audit_log_names_the_key_an_action_was_taken_with(pool: PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    let (_, key) = bot_with_key(&app, "tofu", "admin").await;

    let (status, body) = with_key(
        &app,
        "POST",
        "/api/admin/channels",
        secret(&key),
        Some(json!({ "name": "Managed", "slug": "managed" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    let (_, log) = app.get("/api/admin/audit-log", &id("root")).await;
    let created = log["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|e| e["action"] == "channel.created")
        .expect("a channel.created entry");
    assert_eq!(created["apiKeyId"], key["id"], "{created}");
}
