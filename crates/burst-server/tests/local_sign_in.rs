//! Sign-in with Burst's own accounts (ADR-015): passwords, the access tokens
//! Burst signs, rotating refresh tokens, and the documents a gateway reads to
//! verify those tokens.

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::{TestApp, with_peer};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

const PASSWORD: &str = "correct horse battery";

struct Reply {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    body: Value,
}

async fn send(
    app: &TestApp,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
    body: Option<Value>,
) -> Reply {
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

async fn login(app: &TestApp, username: &str, password: &str) -> Reply {
    send(
        app,
        "POST",
        "/api/auth/login",
        &[],
        Some(json!({ "username": username, "password": password })),
    )
    .await
}

async fn refresh(app: &TestApp, refresh_token: &str) -> Reply {
    send(
        app,
        "POST",
        "/api/auth/refresh",
        &[],
        Some(json!({ "refreshToken": refresh_token })),
    )
    .await
}

async fn me(app: &TestApp, access_token: &str) -> Reply {
    send(
        app,
        "GET",
        "/api/users/me",
        &[("authorization", &format!("Bearer {access_token}"))],
        None,
    )
    .await
}

fn token(reply: &Reply, field: &str) -> String {
    reply.body[field]
        .as_str()
        .unwrap_or_else(|| panic!("no {field} in {}", reply.body))
        .to_string()
}

/// The claims of a JWT, read without verifying it.
fn claims(jwt: &str) -> Value {
    jsonwebtoken::dangerous::insecure_decode_claims::<Value>(jwt).expect("a JWT")
}

async fn standalone(pool: &PgPool) -> TestApp {
    TestApp::new_standalone(pool.clone())
        .with_local_accounts(|_| {})
        .await
}

// ── Signing in ───────────────────────────────────────────────────────────────

#[sqlx::test(migrations = "../../migrations")]
async fn a_password_signs_in_and_its_access_token_authenticates(pool: PgPool) {
    let app = standalone(&pool).await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;

    let signed_in = login(&app, "alice", PASSWORD).await;
    assert_eq!(signed_in.status, StatusCode::OK, "{}", signed_in.body);
    assert_eq!(signed_in.body["tokenType"], "Bearer");
    assert_eq!(signed_in.body["expiresIn"], 900);
    assert_eq!(signed_in.body["refreshTokenExpiresIn"], 7 * 24 * 3600);
    assert_eq!(signed_in.headers["cache-control"], "no-store");

    let reply = me(&app, &token(&signed_in, "accessToken")).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["username"], "alice");
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_email_address_signs_in_too(pool: PgPool) {
    let app = standalone(&pool).await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;

    let reply = login(&app, "alice@test.example", PASSWORD).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
}

/// An identity provider can give a username with an `@`: it does not stand
/// for the email address of the Burst account that has it.
#[sqlx::test(migrations = "../../migrations")]
async fn a_username_from_an_identity_provider_cannot_shadow_an_email_address(pool: PgPool) {
    let app = standalone(&pool).await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;
    common::seed_user(&pool, "alice@test.example").await;

    let reply = login(&app, "alice@test.example", PASSWORD).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let reply = me(&app, &token(&reply, "accessToken")).await;
    assert_eq!(reply.body["username"], "alice");
}

#[sqlx::test(migrations = "../../migrations")]
async fn every_refused_sign_in_gets_the_same_answer(pool: PgPool) {
    let app = standalone(&pool).await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;
    common::seed_user(&pool, "oidc-only").await;
    let gone = common::seed_user_with_password(&pool, "gone", PASSWORD).await;
    sqlx::query("UPDATE users SET deactivated_at = now() WHERE id = $1")
        .bind(gone.id)
        .execute(&pool)
        .await
        .expect("deactivate");
    let bot = common::seed_user_with_password(&pool, "a-bot", PASSWORD).await;
    sqlx::query("UPDATE users SET is_bot = TRUE WHERE id = $1")
        .bind(bot.id)
        .execute(&pool)
        .await
        .expect("make a bot");

    let mut answers = Vec::new();
    for (username, password) in [
        ("alice", "wrong password!"),
        ("nobody", PASSWORD),
        ("oidc-only", PASSWORD),
        ("gone", PASSWORD),
        ("a-bot", PASSWORD),
    ] {
        let reply = login(&app, username, password).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{username}");
        assert_eq!(
            reply.body["type"], "urn:burst:error:invalid-credentials",
            "{username}"
        );
        answers.push(reply.body);
    }
    assert!(answers.windows(2).all(|w| w[0] == w[1]), "{answers:?}");
}

#[sqlx::test(migrations = "../../migrations")]
async fn failed_sign_ins_past_the_limit_are_refused_for_a_while(pool: PgPool) {
    let app = TestApp::new_standalone(pool.clone())
        .with_local_accounts(|local| local.max_failed_logins = 2)
        .await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;
    common::seed_user_with_password(&pool, "bob", PASSWORD).await;

    for _ in 0..2 {
        assert_eq!(
            login(&app, "alice", "wrong password!").await.status,
            StatusCode::UNAUTHORIZED
        );
    }
    let throttled = login(&app, "alice", PASSWORD).await;
    assert_eq!(
        throttled.status,
        StatusCode::TOO_MANY_REQUESTS,
        "{}",
        throttled.body
    );
    assert_eq!(throttled.body["type"], "urn:burst:error:rate-limited");
    let retry_after: u64 = throttled.headers["retry-after"]
        .to_str()
        .expect("text")
        .parse()
        .expect("seconds");
    assert!((1..=900).contains(&retry_after), "{retry_after}");

    assert_eq!(login(&app, "bob", PASSWORD).await.status, StatusCode::OK);
    let unknown = login(&app, "nobody", "wrong password!").await;
    assert_eq!(unknown.status, StatusCode::UNAUTHORIZED, "counted apart");
}

async fn login_from(app: &TestApp, username: &str, password: &str, device: &str) -> Reply {
    send(
        app,
        "POST",
        "/api/auth/login",
        &[],
        Some(json!({ "username": username, "password": password, "deviceToken": device })),
    )
    .await
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_accounts_username_and_email_address_share_its_failures(pool: PgPool) {
    let app = TestApp::new_standalone(pool.clone())
        .with_local_accounts(|local| local.max_failed_logins = 2)
        .await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;

    for _ in 0..2 {
        assert_eq!(
            login(&app, "alice", "wrong password!").await.status,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        login(&app, "alice@test.example", PASSWORD).await.status,
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_device_that_signed_in_before_is_not_locked_out_by_failures_elsewhere(pool: PgPool) {
    let app = TestApp::new_standalone(pool.clone())
        .with_local_accounts(|local| local.max_failed_logins = 2)
        .await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;
    common::seed_user_with_password(&pool, "bob", PASSWORD).await;
    let signed_in = login(&app, "alice", PASSWORD).await;
    let device = token(&signed_in, "deviceToken");
    assert!(
        device.starts_with("burst_dv_") && device.len() == 121,
        "{device}"
    );
    let refreshed = refresh(&app, &token(&signed_in, "refreshToken")).await;
    assert!(
        refreshed.body.get("deviceToken").is_none(),
        "only at sign-in"
    );

    for _ in 0..2 {
        login(&app, "alice", "wrong password!").await;
    }
    assert_eq!(
        login(&app, "alice", PASSWORD).await.status,
        StatusCode::TOO_MANY_REQUESTS,
        "locked out from elsewhere"
    );
    let from_device = login_from(&app, "alice", PASSWORD, &device).await;
    assert_eq!(from_device.status, StatusCode::OK, "{}", from_device.body);

    let device = token(&from_device, "deviceToken");
    for _ in 0..2 {
        assert_eq!(
            login_from(&app, "alice", "wrong password!", &device)
                .await
                .status,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        login_from(&app, "alice", PASSWORD, &device).await.status,
        StatusCode::TOO_MANY_REQUESTS,
        "the device's own failures count too"
    );

    let bobs = token(&login(&app, "bob", PASSWORD).await, "deviceToken");
    let mut forged = token(&from_device, "deviceToken");
    let last = if forged.ends_with('0') { "1" } else { "0" };
    forged.replace_range(forged.len() - 1.., last);
    for other in [bobs, forged] {
        assert_eq!(
            login_from(&app, "alice", PASSWORD, &other).await.status,
            StatusCode::TOO_MANY_REQUESTS,
            "another account's or a forged token counts against the account: {other}"
        );
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn sign_ins_made_at_once_get_no_more_guesses_than_the_limit(pool: PgPool) {
    let app = TestApp::new_standalone(pool.clone())
        .with_local_accounts(|local| local.max_failed_logins = 3)
        .await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;

    let attempts = (0..12).map(|_| login(&app, "alice", "wrong password!"));
    let statuses: Vec<StatusCode> = futures_util::future::join_all(attempts)
        .await
        .into_iter()
        .map(|reply| reply.status)
        .collect();
    let checked = statuses
        .iter()
        .filter(|s| **s == StatusCode::UNAUTHORIZED)
        .count();
    let refused = statuses
        .iter()
        .filter(|s| **s == StatusCode::TOO_MANY_REQUESTS)
        .count();
    assert_eq!((checked, refused), (3, 9), "{statuses:?}");
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_sign_in_past_the_specs_lengths_is_malformed(pool: PgPool) {
    let app = standalone(&pool).await;
    for (username, password) in [
        ("x".repeat(321), PASSWORD.to_string()),
        ("  ".to_string(), PASSWORD.to_string()),
        ("alice".to_string(), "x".repeat(1025)),
        ("alice".to_string(), String::new()),
    ] {
        let reply = login(&app, &username, &password).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{}", username.len());
    }
    assert_eq!(
        login(&app, &"x".repeat(320), PASSWORD).await.status,
        StatusCode::UNAUTHORIZED
    );
}

// ── The access token ─────────────────────────────────────────────────────────

#[sqlx::test(migrations = "../../migrations")]
async fn the_access_token_carries_what_a_gateway_checks(pool: PgPool) {
    let app = standalone(&pool).await;
    let alice = common::seed_user_with_password(&pool, "alice", PASSWORD).await;

    let access = token(&login(&app, "alice", PASSWORD).await, "accessToken");
    let header = jsonwebtoken::decode_header(&access).expect("header");
    assert_eq!(header.alg, jsonwebtoken::Algorithm::ES256);
    let claims = claims(&access);
    assert_eq!(claims["iss"], "urn:burst");
    assert_eq!(claims["aud"], "burst");
    assert_eq!(claims["sub"], burst_core::id::format_user_id(alice.id));
    assert_eq!(claims["groups"], json!(["member"]));
    assert!(
        claims["sid"]
            .as_str()
            .is_some_and(|s| uuid::Uuid::parse_str(s).is_ok())
    );
    let lifetime = claims["exp"].as_i64().expect("exp") - claims["iat"].as_i64().expect("iat");
    assert_eq!(lifetime, 900);

    // The key the discovery document leads to verifies it.
    let discovery = send(
        &app,
        "GET",
        "/.well-known/openid-configuration",
        &[("host", "burst.internal:3000")],
        None,
    )
    .await;
    assert_eq!(discovery.status, StatusCode::OK, "{}", discovery.body);
    assert_eq!(discovery.body["issuer"], "urn:burst");
    assert_eq!(
        discovery.body["jwks_uri"],
        "http://burst.internal:3000/.well-known/jwks.json"
    );
    let jwks = send(&app, "GET", "/.well-known/jwks.json", &[], None).await;
    let keys = jwks.body["keys"].as_array().expect("keys");
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0]["kid"].as_str(), header.kid.as_deref());
    assert_eq!(keys[0]["use"], "sig");
    assert!(keys[0].get("d").is_none(), "no private part");
    let jwk: jsonwebtoken::jwk::Jwk = serde_json::from_value(keys[0].clone()).expect("jwk");
    let mut validation = jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::ES256);
    validation.set_audience(&["burst"]);
    jsonwebtoken::decode::<Value>(
        &access,
        &jsonwebtoken::DecodingKey::from_jwk(&jwk).expect("key"),
        &validation,
    )
    .expect("the published key verifies the token");
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_token_another_key_signed_is_refused(pool: PgPool) {
    let app = standalone(&pool).await;
    let alice = common::seed_user_with_password(&pool, "alice", PASSWORD).await;
    let real = token(&login(&app, "alice", PASSWORD).await, "accessToken");
    let kid = jsonwebtoken::decode_header(&real).expect("header").kid;

    let pkcs8 = aws_lc_rs::signature::EcdsaKeyPair::generate_pkcs8(
        &aws_lc_rs::signature::ECDSA_P256_SHA256_FIXED_SIGNING,
        &aws_lc_rs::rand::SystemRandom::new(),
    )
    .expect("key");
    let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::ES256);
    header.kid = kid;
    let forged = jsonwebtoken::encode(
        &header,
        &claims(&real),
        &jsonwebtoken::EncodingKey::from_ec_der(pkcs8.as_ref()),
    )
    .expect("token");

    assert_eq!(me(&app, &forged).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        me(&app, "not.a.token").await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(me(&app, &real).await.status, StatusCode::OK);
    let _ = alice;
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_websocket_takes_a_burst_access_token(pool: PgPool) {
    let app = standalone(&pool).await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;
    let access = token(&login(&app, "alice", PASSWORD).await, "accessToken");
    let addr = app.serve().await;

    let opened =
        tokio_tungstenite::connect_async(format!("ws://{addr}/ws?access_token={access}")).await;
    assert!(opened.is_ok(), "{:?}", opened.err());
}

#[sqlx::test(migrations = "../../migrations")]
async fn burst_keeps_the_role_of_a_local_account(pool: PgPool) {
    let app = standalone(&pool).await;
    let alice = common::seed_user_with_password(&pool, "alice", PASSWORD).await;
    let access = token(&login(&app, "alice", PASSWORD).await, "accessToken");

    sqlx::query("UPDATE users SET role = 'admin' WHERE id = $1")
        .bind(alice.id)
        .execute(&pool)
        .await
        .expect("promote");
    let reply = me(&app, &access).await;
    assert_eq!(
        reply.body["role"], "admin",
        "the token's groups do not override it"
    );
}

// ── Sessions ─────────────────────────────────────────────────────────────────

#[sqlx::test(migrations = "../../migrations")]
async fn a_refresh_rotates_the_refresh_token(pool: PgPool) {
    let app = standalone(&pool).await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;
    let first = login(&app, "alice", PASSWORD).await;
    let first_refresh = token(&first, "refreshToken");

    let second = refresh(&app, &first_refresh).await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.body);
    assert_eq!(second.headers["cache-control"], "no-store");
    let second_refresh = token(&second, "refreshToken");
    assert_ne!(second_refresh, first_refresh);
    assert_eq!(
        claims(&token(&second, "accessToken"))["sid"],
        claims(&token(&first, "accessToken"))["sid"],
        "the same session"
    );
    assert_eq!(
        me(&app, &token(&second, "accessToken")).await.status,
        StatusCode::OK
    );

    let third = refresh(&app, &second_refresh).await;
    assert_eq!(third.status, StatusCode::OK, "{}", third.body);
}

/// Moves every session's last refresh back past the reuse grace.
async fn past_the_reuse_grace(pool: &PgPool) {
    sqlx::query("UPDATE sessions SET refreshed_at = refreshed_at - interval '61 seconds'")
        .execute(pool)
        .await
        .expect("move the refreshes back");
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_replaced_refresh_token_presented_again_soon_gets_the_same_new_one(pool: PgPool) {
    let app = standalone(&pool).await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;
    let first = token(&login(&app, "alice", PASSWORD).await, "refreshToken");
    let second = refresh(&app, &first).await;
    let second_refresh = token(&second, "refreshToken");

    // A retry after the first answer was lost.
    let retried = refresh(&app, &first).await;
    assert_eq!(retried.status, StatusCode::OK, "{}", retried.body);
    assert_eq!(token(&retried, "refreshToken"), second_refresh);
    assert_eq!(
        me(&app, &token(&retried, "accessToken")).await.status,
        StatusCode::OK
    );

    let third = refresh(&app, &second_refresh).await;
    assert_eq!(third.status, StatusCode::OK, "rotation goes on");
    assert_ne!(token(&third, "refreshToken"), second_refresh);
}

#[sqlx::test(migrations = "../../migrations")]
async fn refreshes_made_at_once_all_get_the_same_new_refresh_token(pool: PgPool) {
    let app = standalone(&pool).await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;
    let first = token(&login(&app, "alice", PASSWORD).await, "refreshToken");

    let replies = futures_util::future::join_all((0..6).map(|_| refresh(&app, &first))).await;
    let tokens: std::collections::HashSet<String> = replies
        .iter()
        .map(|reply| {
            assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
            token(reply, "refreshToken")
        })
        .collect();
    assert_eq!(tokens.len(), 1, "{tokens:?}");
    let current = tokens.into_iter().next().expect("one");
    assert_eq!(refresh(&app, &current).await.status, StatusCode::OK);
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_refresh_token_used_again_ends_its_session(pool: PgPool) {
    let app = standalone(&pool).await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;
    let first = login(&app, "alice", PASSWORD).await;
    let stolen = token(&first, "refreshToken");
    let rotated = refresh(&app, &stolen).await;
    assert_eq!(rotated.status, StatusCode::OK);
    past_the_reuse_grace(&pool).await;

    assert_eq!(
        refresh(&app, &stolen).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        refresh(&app, &token(&rotated, "refreshToken")).await.status,
        StatusCode::UNAUTHORIZED,
        "the session is over for its rightful holder too"
    );
    assert_eq!(
        me(&app, &token(&rotated, "accessToken")).await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn signing_out_ends_the_session_at_once(pool: PgPool) {
    let app = standalone(&pool).await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;
    let signed_in = login(&app, "alice", PASSWORD).await;
    let other_device = login(&app, "alice", PASSWORD).await;
    let refresh_token = token(&signed_in, "refreshToken");
    let body = json!({ "refreshToken": refresh_token });

    let out = send(&app, "POST", "/api/auth/logout", &[], Some(body.clone())).await;
    assert_eq!(out.status, StatusCode::NO_CONTENT);
    assert_eq!(
        me(&app, &token(&signed_in, "accessToken")).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        refresh(&app, &refresh_token).await.status,
        StatusCode::UNAUTHORIZED
    );
    let again = send(&app, "POST", "/api/auth/logout", &[], Some(body)).await;
    assert_eq!(again.status, StatusCode::NO_CONTENT, "already over");

    assert_eq!(
        me(&app, &token(&other_device, "accessToken")).await.status,
        StatusCode::OK,
        "other sessions go on"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_deactivated_user_loses_their_sessions(pool: PgPool) {
    let app = standalone(&pool).await;
    let alice = common::seed_user_with_password(&pool, "alice", PASSWORD).await;
    let signed_in = login(&app, "alice", PASSWORD).await;

    sqlx::query("UPDATE users SET deactivated_at = now() WHERE id = $1")
        .bind(alice.id)
        .execute(&pool)
        .await
        .expect("deactivate");
    assert_eq!(
        me(&app, &token(&signed_in, "accessToken")).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        refresh(&app, &token(&signed_in, "refreshToken"))
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_session_past_its_expiry_cannot_refresh(pool: PgPool) {
    let app = standalone(&pool).await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;
    let signed_in = login(&app, "alice", PASSWORD).await;

    sqlx::query("UPDATE sessions SET expires_at = now() - interval '1 second'")
        .execute(&pool)
        .await
        .expect("expire");
    assert_eq!(
        refresh(&app, &token(&signed_in, "refreshToken"))
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        me(&app, &token(&signed_in, "accessToken")).await.status,
        StatusCode::UNAUTHORIZED
    );
}

// ── The refresh cookie ───────────────────────────────────────────────────────

async fn login_for_a_cookie(app: &TestApp) -> Reply {
    send(
        app,
        "POST",
        "/api/auth/login",
        &[],
        Some(json!({ "username": "alice", "password": PASSWORD, "refreshTokenCookie": true })),
    )
    .await
}

/// The `Set-Cookie` value of a reply, which must have exactly one.
fn set_cookie(reply: &Reply) -> String {
    let values: Vec<_> = reply.headers.get_all("set-cookie").iter().collect();
    assert_eq!(values.len(), 1, "one Set-Cookie: {values:?}");
    values[0].to_str().expect("ascii").to_string()
}

/// The refresh token a `Set-Cookie` value stores.
fn cookie_token(set_cookie: &str) -> String {
    set_cookie
        .strip_prefix("__Host-burst_refresh=")
        .and_then(|rest| rest.split(';').next())
        .unwrap_or_else(|| panic!("not the refresh cookie: {set_cookie}"))
        .to_string()
}

async fn with_cookie(app: &TestApp, uri: &str, token: &str) -> Reply {
    let cookie = format!("theme=dark; __Host-burst_refresh={token}; lang=en");
    send(app, "POST", uri, &[("cookie", &cookie)], Some(json!({}))).await
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_browser_gets_its_refresh_token_as_an_httponly_cookie(pool: PgPool) {
    let app = standalone(&pool).await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;

    let signed_in = login_for_a_cookie(&app).await;
    assert_eq!(signed_in.status, StatusCode::OK, "{}", signed_in.body);
    assert!(
        signed_in.body.get("refreshToken").is_none(),
        "{}",
        signed_in.body
    );
    assert_eq!(signed_in.body["refreshTokenExpiresIn"], 7 * 24 * 3600);
    let cookie = set_cookie(&signed_in);
    assert!(cookie_token(&cookie).starts_with("burst_rt_"), "{cookie}");
    assert!(
        cookie.ends_with("; Path=/; Max-Age=604800; HttpOnly; SameSite=Strict; Secure"),
        "{cookie}"
    );
    assert_eq!(
        me(&app, &token(&signed_in, "accessToken")).await.status,
        StatusCode::OK
    );

    let in_body = login(&app, "alice", PASSWORD).await;
    assert!(
        in_body.headers.get("set-cookie").is_none(),
        "no cookie unless asked"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_refresh_reads_the_cookie_and_answers_with_a_new_one(pool: PgPool) {
    let app = standalone(&pool).await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;
    let first = cookie_token(&set_cookie(&login_for_a_cookie(&app).await));

    let refreshed = with_cookie(&app, "/api/auth/refresh", &first).await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.body);
    assert!(
        refreshed.body.get("refreshToken").is_none(),
        "{}",
        refreshed.body
    );
    assert_eq!(refreshed.headers["cache-control"], "no-store");
    let second = cookie_token(&set_cookie(&refreshed));
    assert_ne!(second, first);
    assert_eq!(
        me(&app, &token(&refreshed, "accessToken")).await.status,
        StatusCode::OK
    );

    let soon = with_cookie(&app, "/api/auth/refresh", &first).await;
    assert_eq!(soon.status, StatusCode::OK, "{}", soon.body);
    assert_eq!(
        cookie_token(&set_cookie(&soon)),
        second,
        "the same new cookie"
    );

    past_the_reuse_grace(&pool).await;
    let reused = with_cookie(&app, "/api/auth/refresh", &first).await;
    assert_eq!(reused.status, StatusCode::UNAUTHORIZED);
    assert!(
        set_cookie(&reused).starts_with("__Host-burst_refresh=; Path=/; Max-Age=0;"),
        "a cookie that no longer refreshes is removed"
    );
    assert_eq!(
        with_cookie(&app, "/api/auth/refresh", &second).await.status,
        StatusCode::UNAUTHORIZED,
        "reusing a replaced cookie ends the session"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_refresh_with_neither_token_nor_cookie_is_refused(pool: PgPool) {
    let app = standalone(&pool).await;
    let reply = send(&app, "POST", "/api/auth/refresh", &[], Some(json!({}))).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert!(reply.headers.get("set-cookie").is_none());
}

#[sqlx::test(migrations = "../../migrations")]
async fn signing_out_by_cookie_ends_the_session_and_removes_the_cookie(pool: PgPool) {
    let app = standalone(&pool).await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;
    let signed_in = login_for_a_cookie(&app).await;
    let cookie = cookie_token(&set_cookie(&signed_in));

    let out = with_cookie(&app, "/api/auth/logout", &cookie).await;
    assert_eq!(out.status, StatusCode::NO_CONTENT);
    assert!(
        set_cookie(&out).starts_with("__Host-burst_refresh=; Path=/; Max-Age=0;"),
        "{}",
        set_cookie(&out)
    );
    assert_eq!(
        me(&app, &token(&signed_in, "accessToken")).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        with_cookie(&app, "/api/auth/refresh", &cookie).await.status,
        StatusCode::UNAUTHORIZED
    );
    let without = send(&app, "POST", "/api/auth/logout", &[], Some(json!({}))).await;
    assert_eq!(without.status, StatusCode::NO_CONTENT, "nothing to end");
}

/// A cookie without the prefix, as a sibling subdomain could set, is not the
/// refresh cookie.
#[sqlx::test(migrations = "../../migrations")]
async fn a_refresh_cookie_without_the_host_prefix_is_ignored(pool: PgPool) {
    let app = standalone(&pool).await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;
    let planted = cookie_token(&set_cookie(&login_for_a_cookie(&app).await));

    let cookie = format!("burst_refresh={planted}");
    let refreshed = send(
        &app,
        "POST",
        "/api/auth/refresh",
        &[("cookie", &cookie)],
        Some(json!({})),
    )
    .await;
    assert_eq!(refreshed.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        with_cookie(&app, "/api/auth/refresh", &planted)
            .await
            .status,
        StatusCode::OK,
        "the session was left alone"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_cookie_is_not_secure_when_configured_so(pool: PgPool) {
    let app = TestApp::new_standalone(pool.clone())
        .with_local_accounts(|local| local.secure_cookie = false)
        .await;
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;
    let cookie = set_cookie(&login_for_a_cookie(&app).await);
    let token = cookie
        .strip_prefix("burst_refresh=")
        .and_then(|rest| rest.split(';').next())
        .unwrap_or_else(|| panic!("no prefix without Secure: {cookie}"));
    assert!(
        cookie.ends_with("; Path=/api/auth; Max-Age=604800; HttpOnly; SameSite=Strict"),
        "{cookie}"
    );

    let cookie = format!("burst_refresh={token}");
    let refreshed = send(
        &app,
        "POST",
        "/api/auth/refresh",
        &[("cookie", &cookie)],
        Some(json!({})),
    )
    .await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.body);
    assert!(set_cookie(&refreshed).starts_with("burst_refresh=burst_rt_"));
}

// ── Behind a gateway ─────────────────────────────────────────────────────────

/// The gateway verified the token against Burst's keys and passes its claims
/// on: they name the user, whatever the consumer and groups headers say.
#[sqlx::test(migrations = "../../migrations")]
async fn behind_a_gateway_burst_claims_name_the_user(pool: PgPool) {
    let app = TestApp::new(pool.clone()).with_local_accounts(|_| {}).await;
    let alice = common::seed_user_with_password(&pool, "alice", PASSWORD).await;
    let signed_in = login(&app, "alice", PASSWORD).await;
    assert_eq!(signed_in.status, StatusCode::OK, "{}", signed_in.body);
    let claims = claims(&token(&signed_in, "accessToken"));
    let sub = claims["sub"].as_str().expect("sub");
    let forwarded = claims.to_string();

    let as_gateway = |claims: String| {
        let app = &app;
        async move {
            send(
                app,
                "GET",
                "/api/users/me",
                &[
                    ("x-auth-consumer", sub),
                    ("x-auth-consumer-groups", "admin"),
                    ("x-auth-claims", &claims),
                ],
                None,
            )
            .await
        }
    };
    let reply = as_gateway(forwarded.clone()).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["id"], sub);
    assert_eq!(
        reply.body["role"], "member",
        "the groups header does not promote"
    );
    let users: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&pool)
        .await
        .expect("count");
    assert_eq!(users, 1, "no user provisioned for the token's subject");

    send(
        &app,
        "POST",
        "/api/auth/logout",
        &[],
        Some(json!({ "refreshToken": token(&signed_in, "refreshToken") })),
    )
    .await;
    assert_eq!(as_gateway(forwarded).await.status, StatusCode::UNAUTHORIZED);
    let _ = alice;
}

// ── Keys and settings ────────────────────────────────────────────────────────

#[sqlx::test(migrations = "../../migrations")]
async fn nodes_starting_together_share_one_signing_key(pool: PgPool) {
    let config = burst_server::config::LocalAccountsConfig::default();
    let (a, b) = tokio::join!(
        burst_server::auth::local::LocalAuth::load(&pool, config.clone()),
        burst_server::auth::local::LocalAuth::load(&pool, config.clone()),
    );
    let (a, b) = (a.expect("first node"), b.expect("second node"));
    assert_eq!(a.jwks(), b.jwks());
    let restarted = burst_server::auth::local::LocalAuth::load(&pool, config)
        .await
        .expect("restart");
    assert_eq!(restarted.jwks(), a.jwks(), "a restart keeps the key");
    let keys: i64 = sqlx::query_scalar("SELECT count(*) FROM signing_keys")
        .fetch_one(&pool)
        .await
        .expect("count");
    assert_eq!(keys, 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn without_local_accounts_their_routes_answer_not_found(pool: PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_password(&pool, "alice", PASSWORD).await;

    assert_eq!(
        login(&app, "alice", PASSWORD).await.status,
        StatusCode::NOT_FOUND
    );
    for uri in [
        "/.well-known/jwks.json",
        "/.well-known/openid-configuration",
    ] {
        let reply = send(&app, "GET", uri, &[("host", "burst")], None).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{uri}");
    }
}
