//! An open socket closes once the credential it was opened with no longer
//! holds: its Burst session ended, its user was deactivated, its API key was
//! revoked.
//!
//! These run a real server on a real port with real WebSocket clients, since
//! the property is about the socket's own loop.

mod common;

use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use burst_server::db;
use common::{TestApp, with_peer};
use futures_util::StreamExt;
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio_tungstenite::tungstenite::Message;
use tower::ServiceExt;

const PASSWORD: &str = "correct horse battery";
/// Long enough for several checks a second apart.
const CLOSES: Duration = Duration::from_secs(5);

/// The close code of `socket`, once the server closes it within `wait`.
/// `None` when it is still open after `wait`.
async fn closed_within(socket: &mut common::Socket, wait: Duration) -> Option<u16> {
    let deadline = tokio::time::Instant::now() + wait;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(left, socket.next()).await {
            Err(_) => return None,
            Ok(Some(Ok(Message::Close(frame)))) => {
                return Some(frame.map(|f| u16::from(f.code)).unwrap_or(1005));
            }
            Ok(None) | Ok(Some(Err(_))) => return Some(1006),
            Ok(Some(Ok(_))) => continue,
        }
    }
}

/// Opens `/ws` with `token` in the query, as a browser does.
async fn connect_with_token(addr: std::net::SocketAddr, token: &str) -> common::Socket {
    let (socket, _) =
        tokio_tungstenite::connect_async(format!("ws://{addr}/ws?access_token={token}"))
            .await
            .expect("websocket handshake");
    socket
}

async fn post(app: &TestApp, uri: &str, body: Value) -> (StatusCode, Value) {
    let request = with_peer(Request::builder(), "127.0.0.1:54321")
        .method("POST")
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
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

/// A Burst instance whose sockets check their credential every second, with
/// a Burst account `erin` signed in: her access and refresh tokens.
async fn signed_in(pool: &PgPool) -> (TestApp, String, String) {
    let app = TestApp::new_standalone(pool.clone())
        .with_local_accounts(|_| {})
        .await
        .with_session_check_secs(1);
    let erin = common::seed_user_with_password(pool, "erin", PASSWORD).await;
    sqlx::query("UPDATE users SET external_id = NULL WHERE id = $1")
        .bind(erin.id)
        .execute(pool)
        .await
        .expect("a Burst account");
    let (status, body) = post(
        &app,
        "/api/auth/login",
        json!({ "username": "erin", "password": PASSWORD }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let access = body["accessToken"].as_str().expect("access").to_string();
    let refresh = body["refreshToken"].as_str().expect("refresh").to_string();
    (app, access, refresh)
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_socket_closes_once_its_session_signs_out(pool: PgPool) {
    let (app, access, refresh) = signed_in(&pool).await;
    let addr = app.serve().await;
    let mut socket = connect_with_token(addr, &access).await;

    let (status, _) = post(&app, "/api/auth/logout", json!({ "refreshToken": refresh })).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    assert_eq!(closed_within(&mut socket, CLOSES).await, Some(1008));
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_socket_stays_open_while_its_session_lives(pool: PgPool) {
    let (app, access, _) = signed_in(&pool).await;
    let addr = app.serve().await;
    let mut socket = connect_with_token(addr, &access).await;

    // Three checks pass.
    assert_eq!(
        closed_within(&mut socket, Duration::from_millis(3500)).await,
        None
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_socket_closes_once_its_user_is_deactivated(pool: PgPool) {
    // An identity provider's user, behind the gateway: no Burst session.
    let app = TestApp::new(pool.clone()).with_session_check_secs(1);
    let frank = common::seed_user(&pool, "frank").await;
    let addr = app.serve().await;
    let mut socket = common::connect(addr, "frank@test.example").await;
    assert_eq!(
        closed_within(&mut socket, Duration::from_millis(1500)).await,
        None,
        "open before the deactivation"
    );

    db::users::deactivate(&pool, frank.id)
        .await
        .expect("deactivate")
        .expect("frank");

    assert_eq!(closed_within(&mut socket, CLOSES).await, Some(1008));
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_socket_closes_once_its_api_key_is_revoked(pool: PgPool) {
    let app = TestApp::new(pool.clone()).with_session_check_secs(1);
    let root = common::seed_user(&pool, "root").await;
    let bot = common::seed_user(&pool, "deploy-bot").await;
    sqlx::query("UPDATE users SET is_bot = TRUE WHERE id = $1")
        .bind(bot.id)
        .execute(&pool)
        .await
        .expect("a bot");
    let key = burst_server::auth::api_key::generate();
    let row = db::api_keys::create(
        &pool,
        &db::api_keys::NewApiKey {
            id: burst_core::id::new_id(),
            user_id: bot.id,
            name: "deploys",
            prefix: &key.prefix,
            secret_hash: &key.hash,
            created_by: root.id,
            expires_at: None,
        },
    )
    .await
    .expect("a key");
    let addr = app.serve().await;
    let mut socket = connect_with_token(addr, &key.secret).await;
    assert_eq!(
        closed_within(&mut socket, Duration::from_millis(1500)).await,
        None,
        "open before the revocation"
    );

    assert!(
        db::api_keys::revoke(&pool, bot.id, row.id)
            .await
            .expect("revoke")
    );

    assert_eq!(closed_within(&mut socket, CLOSES).await, Some(1008));
}
