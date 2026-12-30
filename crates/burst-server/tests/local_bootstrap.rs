//! The first-run bootstrap and the admins an operator creates (ADR-015).

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use burst_server::services::local_accounts::{self, NewAccount, Origin};
use common::{TestApp, with_peer};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

const PASSWORD: &str = "correct horse battery";
const SETUP_TOKEN: &str = "a-setup-token-for-tests";

async fn send(app: &TestApp, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let builder = with_peer(Request::builder(), "127.0.0.1:54321")
        .method(method)
        .uri(uri);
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

async fn available(app: &TestApp) -> bool {
    let (status, body) = send(app, "GET", "/api/auth/bootstrap", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["available"].as_bool().expect("available")
}

async fn standalone(pool: &PgPool) -> TestApp {
    TestApp::new_standalone(pool.clone())
        .with_local_accounts(|local| local.setup_token = Some(SETUP_TOKEN.into()))
        .await
}

async fn user_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(pool)
        .await
        .expect("count")
}

fn account(username: &str) -> NewAccount {
    NewAccount::new(username, None, None, PASSWORD).expect("valid account")
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_bootstrap_creates_the_first_admin_and_signs_them_in(pool: PgPool) {
    let app = standalone(&pool).await;
    assert!(available(&app).await);

    let (status, tokens) = send(
        &app,
        "POST",
        "/api/auth/bootstrap",
        Some(json!({
            "setupToken": SETUP_TOKEN,
            "username": "alice",
            "password": PASSWORD,
            "displayName": "Alice Liddell",
            "email": "alice@example.org",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{tokens}");
    let access = tokens["accessToken"].as_str().expect("access token");

    let me = with_peer(Request::builder(), "127.0.0.1:54321")
        .uri("/api/users/me")
        .header("authorization", format!("Bearer {access}"))
        .body(Body::empty())
        .expect("request");
    let response = app.router.clone().oneshot(me).await.expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    let me: Value = serde_json::from_slice(&bytes).expect("json");
    assert_eq!(me["username"], "alice");
    assert_eq!(me["displayName"], "Alice Liddell");
    assert_eq!(me["role"], "admin");

    assert!(!available(&app).await, "over once a user exists");
    let (action, via): (String, Value) =
        sqlx::query_as("SELECT action, metadata->'via' FROM audit_log")
            .fetch_one(&pool)
            .await
            .expect("an audit entry");
    assert_eq!((action.as_str(), via), ("user.created", json!("bootstrap")));

    let (status, _) = send(
        &app,
        "POST",
        "/api/auth/login",
        Some(json!({ "username": "alice@example.org", "password": PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "the password signs in again");
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_browser_bootstrapping_gets_the_refresh_cookie(pool: PgPool) {
    let app = standalone(&pool).await;
    let builder = with_peer(Request::builder(), "127.0.0.1:54321")
        .method("POST")
        .uri("/api/auth/bootstrap")
        .header("content-type", "application/json");
    let body = json!({
        "setupToken": SETUP_TOKEN,
        "username": "alice",
        "password": PASSWORD,
        "refreshTokenCookie": true,
    });
    let request = builder.body(Body::from(body.to_string())).expect("request");
    let response = app.router.clone().oneshot(request).await.expect("response");
    assert_eq!(response.status(), StatusCode::CREATED);
    let cookie = response.headers()["set-cookie"]
        .to_str()
        .expect("ascii")
        .to_string();
    assert!(
        cookie.starts_with("__Host-burst_refresh=burst_rt_"),
        "{cookie}"
    );
    assert!(cookie.contains("; HttpOnly; SameSite=Strict"), "{cookie}");
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    let tokens: Value = serde_json::from_slice(&bytes).expect("json");
    assert!(tokens.get("refreshToken").is_none(), "{tokens}");
    assert!(tokens["accessToken"].is_string());
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_bootstrap_asks_for_the_setup_token(pool: PgPool) {
    let app = standalone(&pool).await;
    let (status, body) = send(
        &app,
        "POST",
        "/api/auth/bootstrap",
        Some(json!({ "setupToken": "a-wrong-setup-token", "username": "mallory", "password": PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    assert_eq!(body["type"], "urn:burst:error:invalid-credentials");
    assert_eq!(body["detail"], "Invalid setup token");

    let (status, body) = send(
        &app,
        "POST",
        "/api/auth/bootstrap",
        Some(json!({ "username": "mallory", "password": PASSWORD })),
    )
    .await;
    assert!(status.is_client_error(), "without a token: {status} {body}");

    assert_eq!(user_count(&pool).await, 0);
    assert!(available(&app).await, "still open to the operator");
}

/// With no token configured, the one Burst generated at start opens the
/// bootstrap.
#[sqlx::test(migrations = "../../migrations")]
async fn a_generated_setup_token_opens_the_bootstrap(pool: PgPool) {
    let app = TestApp::new_standalone(pool.clone())
        .with_local_accounts(|_| {})
        .await;
    let generated = app
        .state
        .local_auth
        .as_ref()
        .expect("local accounts")
        .setup_token()
        .generated()
        .expect("a generated token")
        .to_owned();

    let (status, _) = send(
        &app,
        "POST",
        "/api/auth/bootstrap",
        Some(json!({ "setupToken": SETUP_TOKEN, "username": "mallory", "password": PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, body) = send(
        &app,
        "POST",
        "/api/auth/bootstrap",
        Some(json!({ "setupToken": generated, "username": "alice", "password": PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(user_count(&pool).await, 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_bootstrap_is_refused_once_the_instance_has_a_user(pool: PgPool) {
    let app = standalone(&pool).await;
    common::seed_user(&pool, "oidc-erin").await;

    assert!(!available(&app).await);
    let (status, body) = send(
        &app,
        "POST",
        "/api/auth/bootstrap",
        Some(json!({ "setupToken": SETUP_TOKEN, "username": "mallory", "password": PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(user_count(&pool).await, 1);
}

/// Inserts racing on an empty instance: only one of them is the first user.
#[sqlx::test(migrations = "../../migrations")]
async fn first_users_racing_leave_one(pool: PgPool) {
    let row = |n: usize| burst_server::db::users::CreateUser {
        id: burst_core::id::new_id(),
        username: format!("admin{n}"),
        display_name: format!("Admin {n}"),
        email: None,
        password_hash: None,
        external_id: None,
        role: "admin".into(),
    };
    // Open the test pool's five connections first, so the inserts overlap.
    let warm = futures_util::future::join_all((0..5).map(|_| pool.acquire())).await;
    drop(warm);
    let rows: Vec<_> = (0..5).map(row).collect();
    let results = futures_util::future::join_all(
        rows.iter()
            .map(|r| burst_server::db::users::create_first(&pool, r)),
    )
    .await;
    let created = results
        .into_iter()
        .map(|r| r.expect("no error"))
        .filter(Option::is_some)
        .count();
    assert_eq!(created, 1);
    assert_eq!(user_count(&pool).await, 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn bootstraps_racing_create_one_admin(pool: PgPool) {
    let (a, b, c) = tokio::join!(
        local_accounts::bootstrap(&pool, account("alice")),
        local_accounts::bootstrap(&pool, account("bob")),
        local_accounts::bootstrap(&pool, account("carol")),
    );
    let created = [a, b, c]
        .into_iter()
        .map(|r| r.expect("no error"))
        .filter(Option::is_some)
        .count();
    assert_eq!(created, 1);
    assert_eq!(user_count(&pool).await, 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_bootstrap_breaking_the_account_rules_creates_nothing(pool: PgPool) {
    let app = standalone(&pool).await;
    for body in [
        json!({ "setupToken": SETUP_TOKEN, "username": "alice", "password": "too short" }),
        json!({ "setupToken": SETUP_TOKEN, "username": "Alice", "password": PASSWORD }),
        json!({
            "setupToken": SETUP_TOKEN,
            "username": "alice",
            "password": PASSWORD,
            "email": "not an address",
        }),
    ] {
        let (status, reply) = send(&app, "POST", "/api/auth/bootstrap", Some(body.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}: {reply}");
    }
    assert_eq!(user_count(&pool).await, 0);
    assert!(available(&app).await);
}

#[sqlx::test(migrations = "../../migrations")]
async fn without_local_accounts_the_bootstrap_is_not_found(pool: PgPool) {
    let app = TestApp::new(pool.clone());
    let (status, _) = send(&app, "GET", "/api/auth/bootstrap", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(
        &app,
        "POST",
        "/api/auth/bootstrap",
        Some(json!({ "setupToken": SETUP_TOKEN, "username": "alice", "password": PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(user_count(&pool).await, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_operator_creates_admins_whether_or_not_there_are_users(pool: PgPool) {
    let app = standalone(&pool).await;
    common::seed_user(&pool, "erin").await;

    let admin = local_accounts::create_admin(
        &pool,
        NewAccount::new("root", None, Some("root@example.org"), PASSWORD).expect("valid"),
        Origin::Cli,
    )
    .await
    .expect("created");
    assert_eq!(admin.role, "admin");
    assert_eq!(admin.external_id, None);
    let (status, _) = send(
        &app,
        "POST",
        "/api/auth/login",
        Some(json!({ "username": "root", "password": PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    for taken in [
        NewAccount::new("root", None, None, PASSWORD),
        NewAccount::new("erin", None, None, PASSWORD),
        NewAccount::new("other", None, Some("root@example.org"), PASSWORD),
    ] {
        let refused = local_accounts::create_admin(&pool, taken.expect("valid"), Origin::Cli).await;
        assert!(
            matches!(refused, Err(burst_server::error::ApiError::Conflict(_))),
            "{refused:?}"
        );
    }
    assert_eq!(user_count(&pool).await, 2);
}
