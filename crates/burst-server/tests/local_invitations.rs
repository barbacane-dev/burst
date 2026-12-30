//! Invitations to create a Burst account, and open registration (ADR-015).

mod common;

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use burst_server::services::local_accounts::{self, NewAccount};
use common::{TestApp, with_peer};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

const PASSWORD: &str = "correct horse battery";

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

async fn send(
    app: &TestApp,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> Reply {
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
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    Reply {
        status,
        headers,
        body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    }
}

async fn app_with(pool: &PgPool, open_registration: bool) -> TestApp {
    TestApp::new_standalone(pool.clone())
        .with_local_accounts(|local| local.open_registration = open_registration)
        .await
}

/// A signed-in Burst account with `role`; its access token.
async fn signed_in(app: &TestApp, pool: &PgPool, username: &str, role: &str) -> String {
    let user = common::seed_user_with_password(pool, username, PASSWORD).await;
    sqlx::query("UPDATE users SET external_id = NULL, role = $2 WHERE id = $1")
        .bind(user.id)
        .bind(role)
        .execute(pool)
        .await
        .expect("role");
    let reply = send(
        app,
        "POST",
        "/api/auth/login",
        None,
        Some(json!({ "username": username, "password": PASSWORD })),
    )
    .await;
    reply.body["accessToken"]
        .as_str()
        .expect("signed in")
        .to_string()
}

async fn invite(app: &TestApp, admin: &str, body: Value) -> Reply {
    send(
        app,
        "POST",
        "/api/admin/invitations",
        Some(admin),
        Some(body),
    )
    .await
}

async fn register(app: &TestApp, body: Value) -> Reply {
    send(app, "POST", "/api/auth/register", None, Some(body)).await
}

async fn look_up(app: &TestApp, token: &str) -> Reply {
    send(
        app,
        "POST",
        "/api/auth/invitation",
        None,
        Some(json!({ "token": token })),
    )
    .await
}

async fn audit_actions(pool: &PgPool) -> Vec<(String, Option<Value>)> {
    sqlx::query_as("SELECT action, metadata FROM audit_log ORDER BY created_at, action")
        .fetch_all(pool)
        .await
        .expect("audit")
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_invitation_creates_an_account_with_its_role_and_signs_it_in(pool: PgPool) {
    let app = app_with(&pool, false).await;
    let admin = signed_in(&app, &pool, "root", "admin").await;

    let created = invite(
        &app,
        &admin,
        json!({ "role": "moderator", "note": "for Dana" }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let token = created.body["token"].as_str().expect("token").to_string();
    assert!(token.starts_with("burst_inv_") && token.len() == "burst_inv_".len() + 64);
    assert_eq!(created.body["role"], "moderator");
    assert_eq!(created.body["note"], "for Dana");
    assert!(created.body["id"].as_str().expect("id").starts_with("inv_"));
    let lifetime = created.body["expiresAt"]
        .as_str()
        .expect("expiry")
        .parse::<jiff::Timestamp>()
        .expect("timestamp")
        .duration_since(jiff::Timestamp::now());
    assert!(
        lifetime > jiff::SignedDuration::from_hours(23)
            && lifetime <= jiff::SignedDuration::from_hours(24),
        "{lifetime:?}"
    );

    let summary = look_up(&app, &token).await;
    assert_eq!(summary.status, StatusCode::OK, "{}", summary.body);
    assert_eq!(summary.body["role"], "moderator");

    let registered = register(
        &app,
        json!({ "invitationToken": token, "username": "dana", "password": PASSWORD, "displayName": "Dana" }),
    )
    .await;
    assert_eq!(
        registered.status,
        StatusCode::CREATED,
        "{}",
        registered.body
    );
    let access = registered.body["accessToken"].as_str().expect("access");
    let me = send(&app, "GET", "/api/users/me", Some(access), None).await;
    assert_eq!(me.body["username"], "dana");
    assert_eq!(me.body["role"], "moderator");
    let external: Option<String> =
        sqlx::query_scalar("SELECT external_id FROM users WHERE username = 'dana'")
            .fetch_one(&pool)
            .await
            .expect("dana");
    assert_eq!(external, None, "a Burst account");

    let again = register(
        &app,
        json!({ "invitationToken": token, "username": "mallory", "password": PASSWORD }),
    )
    .await;
    assert_eq!(again.status, StatusCode::UNAUTHORIZED, "used once");
    assert_eq!(again.body["detail"], "Invalid, used or expired invitation");
    assert_eq!(look_up(&app, &token).await.status, StatusCode::UNAUTHORIZED);

    let actions = audit_actions(&pool).await;
    assert!(actions.contains(&(
        "invitation.created".into(),
        Some(json!({ "role": "moderator" }))
    )));
    assert!(actions.contains(&(
        "user.created".into(),
        Some(json!({ "role": "moderator", "via": "invitation" }))
    )));
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_invitation_grants_any_role_but_admin(pool: PgPool) {
    let app = app_with(&pool, false).await;
    let admin = signed_in(&app, &pool, "root", "admin").await;

    for role in ["integrator", "moderator", "member", "guest"] {
        let reply = invite(&app, &admin, json!({ "role": role })).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{role}: {}", reply.body);
    }
    let admin_role = invite(&app, &admin, json!({ "role": "admin" })).await;
    assert_eq!(admin_role.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        admin_role.body["detail"],
        "an invitation grants integrator, moderator, member or guest"
    );
    for body in [
        json!({ "role": "owner" }),
        json!({ "role": "member", "note": "x".repeat(201) }),
        json!({ "role": "member", "note": "line\\nbreak".replace("\\n", "\n") }),
    ] {
        let reply = invite(&app, &admin, body.clone()).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{body}");
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM invitations")
        .fetch_one(&pool)
        .await
        .expect("count");
    assert_eq!(count, 4);
}

#[sqlx::test(migrations = "../../migrations")]
async fn expired_and_revoked_invitations_are_refused(pool: PgPool) {
    let app = app_with(&pool, false).await;
    let admin = signed_in(&app, &pool, "root", "admin").await;
    let expired = invite(&app, &admin, json!({ "role": "member" })).await;
    let revoked = invite(&app, &admin, json!({ "role": "member" })).await;
    sqlx::query("UPDATE invitations SET expires_at = now() - interval '1 second' WHERE id = $1")
        .bind(
            burst_core::id::parse_prefixed_id(expired.body["id"].as_str().expect("id"), "inv_")
                .expect("uuid"),
        )
        .execute(&pool)
        .await
        .expect("expire");

    let uri = format!(
        "/api/admin/invitations/{}",
        revoked.body["id"].as_str().expect("id")
    );
    assert_eq!(
        send(&app, "DELETE", &uri, Some(&admin), None).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        send(&app, "DELETE", &uri, Some(&admin), None).await.status,
        StatusCode::NOT_FOUND
    );

    for created in [&expired, &revoked] {
        let token = created.body["token"].as_str().expect("token");
        assert_eq!(look_up(&app, token).await.status, StatusCode::UNAUTHORIZED);
        let reply = register(
            &app,
            json!({ "invitationToken": token, "username": "late", "password": PASSWORD }),
        )
        .await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{}", reply.body);
    }
    let users: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&pool)
        .await
        .expect("count");
    assert_eq!(users, 1, "only the admin");
    assert!(
        audit_actions(&pool)
            .await
            .iter()
            .any(|(a, _)| a == "invitation.revoked")
    );
}

/// Acceptances racing on one invitation: the row lock lets one use it. Each
/// holds its transaction open a moment, so they overlap.
#[sqlx::test(migrations = "../../migrations")]
async fn acceptances_racing_on_one_invitation_use_it_once(pool: PgPool) {
    use burst_server::db::invitations;
    use sha2::{Digest, Sha256};

    let app = app_with(&pool, false).await;
    let admin = signed_in(&app, &pool, "root", "admin").await;
    let token = invite(&app, &admin, json!({ "role": "member" })).await.body["token"]
        .as_str()
        .expect("token")
        .to_string();
    let hash = Sha256::digest(token.as_bytes()).to_vec();
    let mut users = Vec::new();
    for name in ["ann", "ben", "cat"] {
        users.push(common::seed_user(&pool, name).await.id);
    }
    let warm = futures_util::future::join_all((0..4).map(|_| pool.acquire())).await;
    drop(warm);

    let accept = |user_id: uuid::Uuid| {
        let (pool, hash) = (pool.clone(), hash.clone());
        async move {
            let mut tx = pool.begin().await.expect("tx");
            let Some(found) = invitations::find_valid_for_update(&mut tx, &hash)
                .await
                .expect("query")
            else {
                return false;
            };
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            invitations::mark_accepted(&mut tx, found.id, user_id)
                .await
                .expect("accept");
            tx.commit().await.expect("commit");
            true
        }
    };
    let (a, b, c) = tokio::join!(accept(users[0]), accept(users[1]), accept(users[2]));
    assert_eq!([a, b, c].into_iter().filter(|used| *used).count(), 1);
}

/// The same through registration, which hashes the password first.
#[sqlx::test(migrations = "../../migrations")]
async fn registrations_with_one_invitation_create_one_account(pool: PgPool) {
    let app = app_with(&pool, false).await;
    let admin = signed_in(&app, &pool, "root", "admin").await;
    let token = invite(&app, &admin, json!({ "role": "member" })).await.body["token"]
        .as_str()
        .expect("token")
        .to_string();

    let account = |name: &str| NewAccount::new(name, None, None, PASSWORD).expect("valid");
    let (a, b) = tokio::join!(
        local_accounts::register(&pool, account("ann"), Some(&token), false),
        local_accounts::register(&pool, account("ben"), Some(&token), false),
    );
    assert_eq!([a, b].into_iter().filter(Result::is_ok).count(), 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_refused_registration_leaves_the_invitation_usable(pool: PgPool) {
    let app = app_with(&pool, false).await;
    let admin = signed_in(&app, &pool, "root", "admin").await;
    let token = invite(&app, &admin, json!({ "role": "member" })).await.body["token"]
        .as_str()
        .expect("token")
        .to_string();

    let short = register(
        &app,
        json!({ "invitationToken": token, "username": "dana", "password": "too short" }),
    )
    .await;
    assert_eq!(short.status, StatusCode::BAD_REQUEST);
    let taken = register(
        &app,
        json!({ "invitationToken": token, "username": "root", "password": PASSWORD }),
    )
    .await;
    assert_eq!(taken.status, StatusCode::CONFLICT, "{}", taken.body);
    assert_eq!(
        look_up(&app, &token).await.status,
        StatusCode::OK,
        "still usable"
    );
    let done = register(
        &app,
        json!({ "invitationToken": token, "username": "dana", "password": PASSWORD }),
    )
    .await;
    assert_eq!(done.status, StatusCode::CREATED);
}

#[sqlx::test(migrations = "../../migrations")]
async fn registration_without_an_invitation_needs_it_open(pool: PgPool) {
    let closed = app_with(&pool, false).await;
    let refused = register(&closed, json!({ "username": "erin", "password": PASSWORD })).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);

    let open = app_with(&pool, true).await;
    let registered = register(
        &open,
        json!({ "username": "erin", "password": PASSWORD, "refreshTokenCookie": true }),
    )
    .await;
    assert_eq!(
        registered.status,
        StatusCode::CREATED,
        "{}",
        registered.body
    );
    assert!(registered.body.get("refreshToken").is_none());
    assert!(
        registered.headers["set-cookie"]
            .to_str()
            .expect("ascii")
            .starts_with("__Host-burst_refresh=burst_rt_")
    );
    let me = send(
        &open,
        "GET",
        "/api/users/me",
        Some(registered.body["accessToken"].as_str().expect("access")),
        None,
    )
    .await;
    assert_eq!(me.body["role"], "member");
    assert!(audit_actions(&pool).await.contains(&(
        "user.created".into(),
        Some(json!({ "role": "member", "via": "registration" }))
    )));
}

#[sqlx::test(migrations = "../../migrations")]
async fn admins_see_and_manage_the_invitations_still_usable(pool: PgPool) {
    let app = app_with(&pool, false).await;
    let admin = signed_in(&app, &pool, "root", "admin").await;
    let member = signed_in(&app, &pool, "mallory", "member").await;
    let kept = invite(&app, &admin, json!({ "role": "guest", "note": "for Gus" })).await;
    let revoked = invite(&app, &admin, json!({ "role": "member" })).await;
    let uri = format!(
        "/api/admin/invitations/{}",
        revoked.body["id"].as_str().expect("id")
    );
    send(&app, "DELETE", &uri, Some(&admin), None).await;

    let list = send(&app, "GET", "/api/admin/invitations", Some(&admin), None).await;
    assert_eq!(list.status, StatusCode::OK);
    let items = list.body["items"].as_array().expect("items");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], kept.body["id"]);
    assert_eq!(items[0]["note"], "for Gus");
    assert!(items[0].get("token").is_none(), "the token is shown once");

    for (method, uri, body) in [
        ("GET", "/api/admin/invitations".to_string(), None),
        (
            "POST",
            "/api/admin/invitations".to_string(),
            Some(json!({ "role": "member" })),
        ),
        (
            "DELETE",
            format!(
                "/api/admin/invitations/{}",
                kept.body["id"].as_str().expect("id")
            ),
            None,
        ),
    ] {
        let reply = send(&app, method, &uri, Some(&member), body).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn without_local_accounts_registration_is_not_found(pool: PgPool) {
    let app = TestApp::new(pool.clone());
    let reply = register(&app, json!({ "username": "erin", "password": PASSWORD })).await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(
        look_up(&app, "burst_inv_x").await.status,
        StatusCode::NOT_FOUND
    );
}
