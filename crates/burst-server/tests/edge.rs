//! The edge layers `main` wraps the API and the web client in (ADR-014):
//! security headers on every response, the request body limit, and CORS.

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use burst_server::config::WebConfig;
use burst_server::edge::{self, Edge};
use burst_server::web::{Web, router};
use tower::ServiceExt;

const ALLOWED_ORIGIN: &str = "https://tools.example.com";

const SECURITY_HEADERS: [(&str, &str); 4] = [
    ("x-frame-options", "DENY"),
    ("x-content-type-options", "nosniff"),
    ("referrer-policy", "strict-origin-when-cross-origin"),
    (
        "permissions-policy",
        "camera=(), microphone=(), geolocation=()",
    ),
];

/// A pool that fails on first use: a request answered with it never reached
/// the database.
fn unreachable_pool() -> sqlx::PgPool {
    sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://burst@127.0.0.1:1/burst")
        .expect("lazy pool")
}

fn edge(max_body_size: u64, origins: &[&str]) -> Edge {
    Edge {
        max_body_size,
        cors_allowed_origins: origins.iter().map(|o| o.to_string()).collect(),
    }
}

/// The API and a web client, wrapped as `main` wraps them. Keep the directory
/// alive while the router is in use.
fn served(app: &common::TestApp, edge: &Edge) -> (axum::Router, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("dir");
    std::fs::write(dir.path().join("index.html"), "<title>Burst</title>").expect("index");
    let web = Web::from_config(&WebConfig {
        root: Some(dir.path().to_string_lossy().into_owned()),
        ..WebConfig::default()
    })
    .expect("web");
    (
        edge::apply(app.router.clone().merge(router(web)), edge),
        dir,
    )
}

async fn send(app: &axum::Router, request: Request<Body>) -> Response {
    app.clone().oneshot(request).await.expect("response")
}

fn get(path: &str) -> Request<Body> {
    common::with_peer(Request::get(path), "127.0.0.1:54321")
        .body(Body::empty())
        .expect("request")
}

fn header_value<'a>(response: &'a Response, name: &str) -> Option<&'a str> {
    response.headers().get(name).and_then(|v| v.to_str().ok())
}

fn assert_security_headers(response: &Response, what: &str) {
    for (name, value) in SECURITY_HEADERS {
        assert_eq!(
            header_value(response, name),
            Some(value),
            "{name} on {what}"
        );
    }
}

async fn problem(response: Response) -> serde_json::Value {
    assert_eq!(
        header_value(&response, "content-type"),
        Some("application/problem+json")
    );
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    serde_json::from_slice(&bytes).expect("problem details")
}

fn multipart(boundary: &str, file: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(b"Content-Disposition: form-data; name=\"content\"\r\n\r\nreport\r\n");
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        b"Content-Disposition: form-data; name=\"files\"; filename=\"report.txt\"\r\n",
    );
    body.extend_from_slice(b"Content-Type: text/plain\r\n\r\n");
    body.extend_from_slice(file);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

/// `body` in 8 KiB chunks with no `Content-Length`, as a chunked upload
/// arrives.
fn streamed(body: Vec<u8>) -> Body {
    let chunks: Vec<Result<bytes::Bytes, std::io::Error>> = body
        .chunks(8 * 1024)
        .map(|c| Ok(bytes::Bytes::copy_from_slice(c)))
        .collect();
    Body::from_stream(futures_util::stream::iter(chunks))
}

#[tokio::test]
async fn every_response_carries_the_security_headers() {
    let app = common::TestApp::new(unreachable_pool());
    let (served, _dir) = served(&app, &edge(1024 * 1024, &[]));

    for (path, status) in [
        ("/channels/ch_0192", StatusCode::OK),
        ("/env.js", StatusCode::OK),
        ("/api/version", StatusCode::UNAUTHORIZED),
        ("/api/nothing-here", StatusCode::NOT_FOUND),
    ] {
        let response = send(&served, get(path)).await;
        assert_eq!(response.status(), status, "{path}");
        assert_security_headers(&response, path);
    }
}

#[tokio::test]
async fn a_body_declared_over_the_limit_is_refused_before_it_is_read() {
    let app = common::TestApp::new(unreachable_pool());
    let (served, _dir) = served(&app, &edge(1024, &[]));

    let request = common::with_peer(
        Request::post("/api/channels/ch_0192/messages"),
        "127.0.0.1:1",
    )
    .header("x-auth-consumer", "alice@test.example")
    .header(header::CONTENT_TYPE, "application/json")
    .header(header::CONTENT_LENGTH, "2048")
    .body(Body::from(vec![b' '; 2048]))
    .expect("request");
    let response = send(&served, request).await;

    // The pool cannot connect: a 413 means no handler ran.
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_security_headers(&response, "a refused body");
    let problem = problem(response).await;
    assert_eq!(problem["type"], "urn:burst:error:payload-too-large");
    assert!(
        problem["detail"]
            .as_str()
            .unwrap_or_default()
            .contains("1024"),
        "{problem}"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_upload_streamed_past_the_limit_is_refused(pool: sqlx::PgPool) {
    let app = common::TestApp::new(pool.clone());
    let alice = common::seed_user(&pool, "alice").await;
    let channel = common::seed_channel(&pool, "general", alice.id).await;
    let (served, _dir) = served(&app, &edge(64 * 1024, &[]));
    let boundary = "edge-test-boundary";
    let upload = |file: Vec<u8>| {
        common::with_peer(
            Request::post(format!("/api/channels/ch_{}/messages", channel.id)),
            "127.0.0.1:1",
        )
        .header("x-auth-consumer", "alice@test.example")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(streamed(multipart(boundary, &file)))
        .expect("request")
    };

    // Under storage.max_file_size, so only the body limit refuses it.
    let response = send(&served, upload(vec![b'a'; 128 * 1024])).await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(
        problem(response).await["type"],
        "urn:burst:error:payload-too-large"
    );

    let response = send(&served, upload(vec![b'a'; 16 * 1024])).await;
    assert_eq!(response.status(), StatusCode::CREATED);
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_json_message_over_its_reader_limit_is_413(pool: sqlx::PgPool) {
    let app = common::TestApp::new(pool.clone());
    let alice = common::seed_user(&pool, "alice").await;
    let channel = common::seed_channel(&pool, "general", alice.id).await;
    let (served, _dir) = served(&app, &edge(8 * 1024 * 1024, &[]));

    // The JSON form of a message reads at most 1 MiB, below the body limit.
    let content = "a".repeat(1024 * 1024 + 1);
    let request = common::with_peer(
        Request::post(format!("/api/channels/ch_{}/messages", channel.id)),
        "127.0.0.1:1",
    )
    .header("x-auth-consumer", "alice@test.example")
    .header(header::CONTENT_TYPE, "application/json")
    .body(Body::from(
        serde_json::to_vec(&serde_json::json!({ "content": content })).expect("json"),
    ))
    .expect("request");
    let response = send(&served, request).await;

    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(
        problem(response).await["type"],
        "urn:burst:error:payload-too-large"
    );
}

fn preflight(origin: &str) -> Request<Body> {
    common::with_peer(
        Request::options("/api/channels").header(header::ORIGIN, origin),
        "127.0.0.1:54321",
    )
    .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
    .header(
        header::ACCESS_CONTROL_REQUEST_HEADERS,
        "authorization,content-type",
    )
    .body(Body::empty())
    .expect("request")
}

#[tokio::test]
async fn cors_answers_the_configured_origins_only() {
    let app = common::TestApp::new(unreachable_pool());
    let (served, _dir) = served(&app, &edge(1024 * 1024, &[ALLOWED_ORIGIN]));

    let response = send(&served, preflight(ALLOWED_ORIGIN)).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_value(&response, "access-control-allow-origin"),
        Some(ALLOWED_ORIGIN)
    );
    let methods = header_value(&response, "access-control-allow-methods").unwrap_or_default();
    assert!(methods.contains("POST"), "{methods}");
    let headers = header_value(&response, "access-control-allow-headers").unwrap_or_default();
    assert!(headers.contains("authorization"), "{headers}");
    assert!(headers.contains("content-type"), "{headers}");
    assert_eq!(
        header_value(&response, "access-control-allow-credentials"),
        None
    );
    assert_security_headers(&response, "a preflight answer");

    let response = send(&served, preflight("https://elsewhere.example")).await;
    assert_eq!(header_value(&response, "access-control-allow-origin"), None);

    // An error from an allowed origin is readable by its script.
    let request = common::with_peer(
        Request::get("/api/version").header(header::ORIGIN, ALLOWED_ORIGIN),
        "127.0.0.1:54321",
    )
    .body(Body::empty())
    .expect("request");
    let response = send(&served, request).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        header_value(&response, "access-control-allow-origin"),
        Some(ALLOWED_ORIGIN)
    );
    let vary = header_value(&response, "vary").unwrap_or_default();
    assert!(vary.to_ascii_lowercase().contains("origin"), "{vary}");
}

#[tokio::test]
async fn without_origins_no_cors_headers_are_sent() {
    let app = common::TestApp::new(unreachable_pool());
    let (served, _dir) = served(&app, &edge(1024 * 1024, &[]));

    let response = send(&served, preflight(ALLOWED_ORIGIN)).await;
    assert_eq!(header_value(&response, "access-control-allow-origin"), None);
}
