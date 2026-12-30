//! Web push (ADR-019): subscriptions, and what reaches a browser's push
//! service. A push service on a loopback port stands in for the browser
//! vendors' and decrypts each push with the browser's private key.

mod common;

use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aws_lc_rs::aead::{AES_128_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use aws_lc_rs::agreement::{self, ECDH_P256, PrivateKey, UnparsedPublicKey};
use aws_lc_rs::hkdf::{HKDF_SHA256, KeyType, Salt};
use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use burst_server::db;
use serde_json::{Value, json};
use uuid::Uuid;

const SUBSCRIPTIONS: &str = "/api/users/me/push-subscriptions";
const ORIGIN: &str = "https://chat.example.com";
/// How long a push may take to arrive.
const ARRIVES: Duration = Duration::from_secs(5);
/// How long to go on waiting for a push that must not arrive, once one sent
/// with it has arrived.
const STAYS_AWAY: Duration = Duration::from_millis(500);

fn auth(username: &str) -> String {
    format!("{username}@test.example")
}

// ── A push service ──────────────────────────────────────────────────────────

struct Received {
    id: String,
    headers: HeaderMap,
    body: Vec<u8>,
}

#[derive(Clone, Default)]
struct PushService {
    received: Arc<Mutex<Vec<Received>>>,
    /// Subscriptions it answers 410 Gone for.
    gone: Arc<Mutex<HashSet<String>>>,
    addr: Option<SocketAddr>,
}

async fn receive(
    State(service): State<PushService>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> StatusCode {
    let gone = service.gone.lock().unwrap().contains(&id);
    service.received.lock().unwrap().push(Received {
        id,
        headers,
        body: body.to_vec(),
    });
    if gone {
        StatusCode::GONE
    } else {
        StatusCode::CREATED
    }
}

impl PushService {
    async fn start() -> Self {
        let mut service = Self::default();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        service.addr = Some(listener.local_addr().unwrap());
        let router = Router::new()
            .route("/push/{id}", post(receive))
            .with_state(service.clone());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        service
    }

    fn origin(&self) -> String {
        format!("http://{}", self.addr.unwrap())
    }

    /// Waits for a push to the browser `id`, and removes it.
    async fn next_for(&self, id: &str) -> Option<Received> {
        let deadline = tokio::time::Instant::now() + ARRIVES;
        while tokio::time::Instant::now() < deadline {
            {
                let mut received = self.received.lock().unwrap();
                if let Some(at) = received.iter().position(|r| r.id == id) {
                    return Some(received.remove(at));
                }
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        None
    }

    fn count_for(&self, id: &str) -> usize {
        self.received
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.id == id)
            .count()
    }
}

// ── A browser ───────────────────────────────────────────────────────────────

struct Browser {
    id: String,
    key: PrivateKey,
    auth: [u8; 16],
    endpoint: String,
}

impl Browser {
    fn new(service: &PushService, id: &str) -> Self {
        Self {
            id: id.into(),
            key: PrivateKey::generate(&ECDH_P256).unwrap(),
            auth: *Uuid::now_v7().as_bytes(),
            endpoint: format!("{}/push/{id}", service.origin()),
        }
    }

    fn subscription(&self) -> Value {
        json!({
            "endpoint": self.endpoint,
            "keys": {
                "p256dh": URL_SAFE_NO_PAD.encode(self.key.compute_public_key().unwrap().as_ref()),
                "auth": URL_SAFE_NO_PAD.encode(self.auth),
            },
            "device": format!("{} browser", self.id),
            "origin": ORIGIN,
        })
    }

    /// The push decrypted, as the browser reads it (RFC 8291).
    fn open(&self, body: &[u8]) -> Value {
        struct Len(usize);
        impl KeyType for Len {
            fn len(&self) -> usize {
                self.0
            }
        }
        fn expand(prk: &aws_lc_rs::hkdf::Prk, info: &[u8], len: usize) -> Vec<u8> {
            let mut out = vec![0; len];
            prk.expand(&[info], Len(len))
                .unwrap()
                .fill(&mut out)
                .unwrap();
            out
        }
        let (salt, rest) = body.split_at(16);
        let (id_len, rest) = rest[4..].split_first().unwrap();
        let (as_public, ciphertext) = rest.split_at(usize::from(*id_len));
        let ua_public = self.key.compute_public_key().unwrap();
        let ikm = agreement::agree(
            &self.key,
            UnparsedPublicKey::new(&ECDH_P256, as_public),
            (),
            |secret| {
                let info = [b"WebPush: info\0".as_slice(), ua_public.as_ref(), as_public].concat();
                Ok(expand(
                    &Salt::new(HKDF_SHA256, &self.auth).extract(secret),
                    &info,
                    32,
                ))
            },
        )
        .unwrap();
        let prk = Salt::new(HKDF_SHA256, salt).extract(&ikm);
        let key = LessSafeKey::new(
            UnboundKey::new(
                &AES_128_GCM,
                &expand(&prk, b"Content-Encoding: aes128gcm\0", 16),
            )
            .unwrap(),
        );
        let nonce = expand(&prk, b"Content-Encoding: nonce\0", 12);
        let mut record = ciphertext.to_vec();
        let plain = key
            .open_in_place(
                Nonce::try_assume_unique_for_key(&nonce).unwrap(),
                Aad::empty(),
                &mut record,
            )
            .expect("the push decrypts with the browser's key");
        let (delimiter, text) = plain.split_last().unwrap();
        assert_eq!(*delimiter, 0x02);
        serde_json::from_slice(text).expect("a JSON payload")
    }
}

// ── Setup ───────────────────────────────────────────────────────────────────

struct Setup {
    app: common::TestApp,
    pool: sqlx::PgPool,
    service: PushService,
    channel: String,
    bob: Uuid,
}

/// `general`, owned by alice, with bob and carol as members, and push on
/// toward the local push service.
async fn setup(
    pool: &sqlx::PgPool,
    configure: impl FnOnce(&mut burst_server::config::PushConfig),
) -> Setup {
    let service = PushService::start().await;
    let app = common::TestApp::new(pool.clone())
        .with_push(|push| {
            push.endpoint_hosts.push("127.0.0.1".into());
            configure(push);
        })
        .await;
    let alice = common::seed_user(pool, "alice").await.id;
    let bob = common::seed_user(pool, "bob").await.id;
    let carol = common::seed_user(pool, "carol").await.id;
    let channel = common::seed_channel(pool, "general", alice).await.id;
    for user in [bob, carol] {
        db::channels::add_member(pool, channel, user, "member")
            .await
            .unwrap();
    }
    Setup {
        app,
        pool: pool.clone(),
        service,
        channel: burst_core::id::format_channel_id(channel),
        bob,
    }
}

impl Setup {
    async fn subscribe(&self, user: &str, browser: &Browser) -> Value {
        let (status, body) = self
            .app
            .post(SUBSCRIPTIONS, &auth(user), browser.subscription())
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body
    }

    async fn post(&self, content: &str) -> Value {
        let (status, body) = self
            .app
            .post(
                &format!("/api/channels/{}/messages", self.channel),
                &auth("alice"),
                json!({ "content": content }),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body
    }

    async fn devices(&self, user: &str) -> Vec<Value> {
        let (status, body) = self.app.get(SUBSCRIPTIONS, &auth(user)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["items"].as_array().unwrap().clone()
    }
}

// ── Subscriptions ───────────────────────────────────────────────────────────

#[sqlx::test(migrations = "../../migrations")]
async fn a_member_subscribes_sees_and_removes_a_device(pool: sqlx::PgPool) {
    let s = setup(&pool, |_| {}).await;
    let browser = Browser::new(&s.service, "phone");
    let created = s.subscribe("bob", &browser).await;
    assert_eq!(created["device"], "phone browser");
    assert!(created["id"].as_str().unwrap().starts_with("psub_"));

    let devices = s.devices("bob").await;
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0]["id"], created["id"]);
    assert!(
        devices[0].get("endpoint").is_none(),
        "endpoints are never returned"
    );
    assert!(s.devices("carol").await.is_empty());

    let path = format!("{SUBSCRIPTIONS}/{}", created["id"].as_str().unwrap());
    let (status, _) = s.app.delete(&path, &auth("carol")).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "not carol's to remove");
    let (status, _) = s.app.delete(&path, &auth("bob")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(s.devices("bob").await.is_empty());
    let (status, _) = s.app.delete(&path, &auth("bob")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "../../migrations")]
async fn subscribing_a_browser_again_replaces_its_subscription(pool: sqlx::PgPool) {
    let s = setup(&pool, |_| {}).await;
    let browser = Browser::new(&s.service, "shared");
    let first = s.subscribe("bob", &browser).await;
    let again = s.subscribe("bob", &browser).await;
    assert_eq!(again["id"], first["id"], "the same browser keeps its id");
    assert_eq!(again["createdAt"], first["createdAt"]);
    assert_eq!(s.devices("bob").await.len(), 1);

    // Carol signs in on the same browser: its pushes are hers now.
    let carols = s.subscribe("carol", &browser).await;
    assert_ne!(carols["id"], first["id"]);
    assert!(s.devices("bob").await.is_empty());
    assert_eq!(s.devices("carol").await.len(), 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn only_the_listed_push_services_are_accepted(pool: sqlx::PgPool) {
    let s = setup(&pool, |_| {}).await;
    let browser = Browser::new(&s.service, "x");
    for endpoint in [
        "https://example.com/push/x".to_string(),
        "http://127.0.0.2:4100/push/x".into(),
        "http://localhost:3001/metrics".into(),
        format!("ftp://{}/push/x", s.service.addr.unwrap()),
    ] {
        let mut body = browser.subscription();
        body["endpoint"] = json!(endpoint);
        let (status, answer) = s.app.post(SUBSCRIPTIONS, &auth("bob"), body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{endpoint}: {answer}");
    }
    assert!(s.devices("bob").await.is_empty());
}

/// The browser's public key with its last byte changed: 65 bytes, not a point.
fn off_curve(browser: &Browser) -> String {
    let mut point = browser.key.compute_public_key().unwrap().as_ref().to_vec();
    point[64] ^= 1;
    URL_SAFE_NO_PAD.encode(point)
}

#[sqlx::test(migrations = "../../migrations")]
async fn malformed_keys_devices_and_origins_are_refused(pool: sqlx::PgPool) {
    let s = setup(&pool, |_| {}).await;
    let browser = Browser::new(&s.service, "x");
    let cases: [(&str, Value); 7] = [
        ("/keys/p256dh", json!(URL_SAFE_NO_PAD.encode([4u8; 33]))),
        ("/keys/p256dh", json!(URL_SAFE_NO_PAD.encode([3u8; 65]))),
        ("/keys/p256dh", json!(off_curve(&browser))),
        ("/keys/auth", json!(URL_SAFE_NO_PAD.encode([1u8; 15]))),
        ("/device", json!("   ")),
        ("/origin", json!("http://chat.example.com")),
        ("/origin", json!("https://chat.example.com/channels")),
    ];
    for (pointer, value) in cases {
        let mut body = browser.subscription();
        *body.pointer_mut(pointer).unwrap() = value.clone();
        let (status, answer) = s.app.post(SUBSCRIPTIONS, &auth("bob"), body).await;
        assert_eq!(
            status,
            StatusCode::BAD_REQUEST,
            "{pointer} = {value}: {answer}"
        );
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn with_push_off_its_routes_answer_404(pool: sqlx::PgPool) {
    let app = common::TestApp::new(pool.clone());
    common::seed_user(&pool, "bob").await;
    for path in ["/api/push/key", SUBSCRIPTIONS] {
        let (status, _) = app.get(path, &auth("bob")).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    let subscription = json!({
        "endpoint": "https://fcm.googleapis.com/fcm/send/x",
        "keys": {
            "p256dh": URL_SAFE_NO_PAD.encode(PrivateKey::generate(&ECDH_P256).unwrap().compute_public_key().unwrap().as_ref()),
            "auth": URL_SAFE_NO_PAD.encode([1u8; 16]),
        },
        "device": "phone",
        "origin": ORIGIN,
    });
    let (status, _) = app.post(SUBSCRIPTIONS, &auth("bob"), subscription).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_key_is_the_instances_and_outlives_a_restart(pool: sqlx::PgPool) {
    let s = setup(&pool, |_| {}).await;
    let (status, first) = s.app.get("/api/push/key", &auth("bob")).await;
    assert_eq!(status, StatusCode::OK);
    let key = first["publicKey"].as_str().unwrap();
    assert_eq!(URL_SAFE_NO_PAD.decode(key).unwrap().len(), 65);

    let restarted = common::TestApp::new(pool.clone()).with_push(|_| {}).await;
    let (_, second) = restarted.get("/api/push/key", &auth("bob")).await;
    assert_eq!(second["publicKey"], key);
}

// ── Delivery ────────────────────────────────────────────────────────────────

#[sqlx::test(migrations = "../../migrations")]
async fn a_message_reaches_the_browser_encrypted_and_signed(pool: sqlx::PgPool) {
    let s = setup(&pool, |_| {}).await;
    let browser = Browser::new(&s.service, "bob-phone");
    s.subscribe("bob", &browser).await;
    let message = s.post("lunch at noon?").await;

    let push = s.service.next_for("bob-phone").await.expect("a push");
    let header = |name: &str| {
        push.headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    };
    assert_eq!(header("content-encoding"), "aes128gcm");
    assert_eq!(header("ttl"), "86400");
    assert_eq!(header("urgency"), "high");
    let channel_uuid = s.channel.strip_prefix("ch_").unwrap().replace('-', "");
    assert_eq!(header("topic"), channel_uuid);

    let payload = browser.open(&push.body);
    assert_eq!(payload["title"], "alice in #general");
    assert_eq!(payload["body"], "lunch at noon?");
    assert_eq!(payload["tag"], s.channel);
    assert_eq!(payload["channelId"], s.channel);
    assert_eq!(payload["messageId"], message["id"]);
    assert!(payload.get("threadId").is_none());

    // Signed with the key browsers subscribe with, for this push service,
    // naming the instance.
    let (_, key) = s.app.get("/api/push/key", &auth("bob")).await;
    let authorization = header("authorization");
    let (token, k) = authorization
        .strip_prefix("vapid t=")
        .and_then(|rest| rest.split_once(", k="))
        .expect("vapid authorization");
    assert_eq!(k, key["publicKey"]);
    let point = URL_SAFE_NO_PAD.decode(k).unwrap();
    let decoding = jsonwebtoken::DecodingKey::from_ec_components(
        &URL_SAFE_NO_PAD.encode(&point[1..33]),
        &URL_SAFE_NO_PAD.encode(&point[33..]),
    )
    .unwrap();
    let mut validation = jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::ES256);
    validation.set_audience(&[s.service.origin()]);
    let claims = jsonwebtoken::decode::<Value>(token, &decoding, &validation)
        .expect("the token verifies")
        .claims;
    assert_eq!(claims["sub"], ORIGIN);
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_contact_setting_replaces_the_instance_origin(pool: sqlx::PgPool) {
    let s = setup(&pool, |push| {
        push.contact = Some("mailto:ops@example.com".into())
    })
    .await;
    let browser = Browser::new(&s.service, "bob-phone");
    s.subscribe("bob", &browser).await;
    s.post("hello").await;
    let push = s.service.next_for("bob-phone").await.expect("a push");
    let authorization = push.headers["authorization"].to_str().unwrap();
    let token = authorization
        .strip_prefix("vapid t=")
        .unwrap()
        .split(", k=")
        .next()
        .unwrap();
    let claims: Value = serde_json::from_slice(
        &URL_SAFE_NO_PAD
            .decode(token.split('.').nth(1).unwrap())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(claims["sub"], "mailto:ops@example.com");
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_member_active_in_a_client_gets_no_push(pool: sqlx::PgPool) {
    let s = setup(&pool, |_| {}).await;
    let (bob_phone, carol_phone) = (
        Browser::new(&s.service, "bob"),
        Browser::new(&s.service, "carol"),
    );
    s.subscribe("bob", &bob_phone).await;
    s.subscribe("carol", &carol_phone).await;
    db::client_activity::mark_active(&s.pool, Uuid::now_v7(), s.bob)
        .await
        .unwrap();

    s.post("everyone?").await;
    assert!(
        s.service.next_for("carol").await.is_some(),
        "carol uses no client"
    );
    tokio::time::sleep(STAYS_AWAY).await;
    assert_eq!(s.service.count_for("bob"), 0, "bob is at his desk");
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_quiet_member_gets_no_push(pool: sqlx::PgPool) {
    let s = setup(&pool, |_| {}).await;
    let (bob_phone, carol_phone) = (
        Browser::new(&s.service, "bob"),
        Browser::new(&s.service, "carol"),
    );
    s.subscribe("bob", &bob_phone).await;
    s.subscribe("carol", &carol_phone).await;
    let until =
        burst_core::time::rfc3339(jiff::Timestamp::now() + jiff::SignedDuration::from_mins(60));
    let (status, _) = s
        .app
        .put_json(
            "/api/users/me/do-not-disturb",
            &auth("bob"),
            json!({ "snoozeUntil": until }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    s.post("anyone?").await;
    assert!(s.service.next_for("carol").await.is_some());
    tokio::time::sleep(STAYS_AWAY).await;
    assert_eq!(s.service.count_for("bob"), 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn without_message_text_a_push_carries_no_content(pool: sqlx::PgPool) {
    let s = setup(&pool, |push| push.message_text = false).await;
    let browser = Browser::new(&s.service, "bob-phone");
    s.subscribe("bob", &browser).await;
    s.post("the launch code is 1234").await;
    let push = s.service.next_for("bob-phone").await.expect("a push");
    let payload = browser.open(&push.body);
    assert_eq!(payload["title"], "alice in #general");
    assert_eq!(payload["body"], "sent a message");
    assert!(!payload.to_string().contains("1234"), "{payload}");
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_subscription_the_push_service_forgot_is_deleted(pool: sqlx::PgPool) {
    let s = setup(&pool, |_| {}).await;
    let browser = Browser::new(&s.service, "old-laptop");
    s.subscribe("bob", &browser).await;
    s.service.gone.lock().unwrap().insert("old-laptop".into());

    s.post("still there?").await;
    assert!(s.service.next_for("old-laptop").await.is_some());
    for _ in 0..50 {
        if s.devices("bob").await.is_empty() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the subscription answered 410 was kept");
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_subscription_ends_with_the_session_it_was_made_with(pool: sqlx::PgPool) {
    let s = setup(&pool, |_| {}).await;
    let browser = Browser::new(&s.service, "kiosk");
    s.subscribe("bob", &browser).await;
    let session = Uuid::now_v7();
    db::sessions::create(
        &s.pool,
        session,
        s.bob,
        &[9u8; 32],
        jiff::Timestamp::now() + jiff::SignedDuration::from_hours(1),
    )
    .await
    .unwrap();
    sqlx::query("UPDATE push_subscriptions SET session_id = $1 WHERE user_id = $2")
        .bind(session)
        .bind(s.bob)
        .execute(&s.pool)
        .await
        .unwrap();
    assert_eq!(
        s.devices("bob").await.len(),
        1,
        "control: the session is live"
    );

    db::sessions::revoke(&s.pool, session).await.unwrap();
    assert!(s.devices("bob").await.is_empty(), "signed out");
    s.post("are you there?").await;
    tokio::time::sleep(STAYS_AWAY).await;
    assert_eq!(s.service.count_for("kiosk"), 0);

    burst_server::services::cleanup::push_cleanup(&s.pool)
        .await
        .unwrap();
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM push_subscriptions")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(left, 0, "the cleanup removes it");
}

// ── Activity over the socket ────────────────────────────────────────────────

async fn activity_rows(pool: &sqlx::PgPool, user: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM client_activity WHERE user_id = $1 AND active_until > now()",
    )
    .bind(user)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn eventually(pool: &sqlx::PgPool, user: Uuid, rows: i64) {
    for _ in 0..100 {
        if activity_rows(pool, user).await == rows {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!(
        "expected {rows} activity rows, found {}",
        activity_rows(pool, user).await
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_client_reports_its_activity_over_its_socket(pool: sqlx::PgPool) {
    use futures_util::SinkExt;
    use tokio_tungstenite::tungstenite::Message;

    let s = setup(&pool, |_| {}).await;
    let addr = s.app.serve().await;
    let mut socket = common::connect(addr, &auth("bob")).await;

    socket
        .send(Message::Text(r#"{"type":"activity","active":true}"#.into()))
        .await
        .unwrap();
    eventually(&pool, s.bob, 1).await;

    tokio::time::sleep(Duration::from_millis(1100)).await;
    socket
        .send(Message::Text(
            r#"{"type":"activity","active":false}"#.into(),
        ))
        .await
        .unwrap();
    eventually(&pool, s.bob, 0).await;

    // Reported within a second of the last record, a change waits for the
    // next report.
    socket
        .send(Message::Text(r#"{"type":"activity","active":true}"#.into()))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(activity_rows(&pool, s.bob).await, 0);
    tokio::time::sleep(Duration::from_millis(800)).await;
    socket
        .send(Message::Text(r#"{"type":"activity","active":true}"#.into()))
        .await
        .unwrap();
    eventually(&pool, s.bob, 1).await;

    // A closed socket's client is no longer in use.
    socket.close(None).await.unwrap();
    eventually(&pool, s.bob, 0).await;
}
