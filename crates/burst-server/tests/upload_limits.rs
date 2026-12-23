//! Read limits on request bodies: a form stops being read once a field or the
//! whole form passes its limit, and every body past a limit answers `413`.

mod common;

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use axum::{
    body::{Body, Bytes},
    http::{Request, StatusCode},
};
use tower::ServiceExt;

const MAX_FILE: u64 = 64 * 1024;
const MAX_MESSAGE: u64 = 160 * 1024;
const CHUNK: usize = 16 * 1024;
const BOUNDARY: &str = "----UploadLimits";

/// A field of a multipart form: name, file name, content type, data.
type Part<'a> = (&'a str, Option<&'a str>, Option<&'a str>, Vec<u8>);

fn form(parts: &[Part]) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, file_name, content_type, data) in parts {
        body.extend_from_slice(format!("--{BOUNDARY}\r\n").as_bytes());
        let disposition = match file_name {
            Some(f) => {
                format!("Content-Disposition: form-data; name=\"{name}\"; filename=\"{f}\"\r\n")
            }
            None => format!("Content-Disposition: form-data; name=\"{name}\"\r\n"),
        };
        body.extend_from_slice(disposition.as_bytes());
        if let Some(ct) = content_type {
            body.extend_from_slice(format!("Content-Type: {ct}\r\n").as_bytes());
        }
        body.extend_from_slice(b"\r\n");
        body.extend_from_slice(data);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

/// Streams `body` in chunks with no `Content-Length`, yielding before each
/// chunk as a network peer would; `pulled` counts the bytes the server read.
fn trickled(body: Vec<u8>, pulled: Arc<AtomicUsize>) -> Body {
    let chunks: Vec<Bytes> = body.chunks(CHUNK).map(Bytes::copy_from_slice).collect();
    let stream = futures_util::stream::unfold(chunks.into_iter(), move |mut chunks| {
        let pulled = pulled.clone();
        async move {
            tokio::task::yield_now().await;
            let chunk = chunks.next()?;
            pulled.fetch_add(chunk.len(), Ordering::SeqCst);
            Some((Ok::<_, std::io::Error>(chunk), chunks))
        }
    });
    Body::from_stream(stream)
}

async fn post(
    app: &common::TestApp,
    uri: &str,
    user: &str,
    content_type: &str,
    body: Body,
) -> (StatusCode, serde_json::Value) {
    let req = common::with_peer(Request::builder(), "127.0.0.1:54321")
        .method("POST")
        .uri(uri)
        .header("x-auth-consumer", user)
        .header("content-type", content_type)
        .body(body)
        .unwrap();
    let response = app.router.clone().oneshot(req).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

fn multipart() -> String {
    format!("multipart/form-data; boundary={BOUNDARY}")
}

async fn channel_app(pool: &sqlx::PgPool, max_files: usize) -> (common::TestApp, String) {
    let app = common::TestApp::new(pool.clone()).with_storage(|s| {
        s.max_file_size = MAX_FILE;
        s.max_files_per_message = max_files;
        s.max_message_size = MAX_MESSAGE;
    });
    let alice = common::seed_user(pool, "alice").await;
    let ch = common::seed_channel(pool, "general", alice.id).await;
    (app, format!("/api/channels/ch_{}/messages", ch.id))
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_file_at_max_file_size_is_accepted(pool: sqlx::PgPool) {
    let (app, uri) = channel_app(&pool, 1).await;
    let body = form(&[
        ("content", None, None, b"exactly the limit".to_vec()),
        (
            "files",
            Some("full.bin"),
            Some("application/octet-stream"),
            vec![7; MAX_FILE as usize],
        ),
    ]);

    let (status, msg) = post(
        &app,
        &uri,
        "alice@test.example",
        &multipart(),
        Body::from(body),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED, "{msg}");
    assert_eq!(msg["attachments"][0]["fileSize"], MAX_FILE);
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_file_past_max_file_size_is_refused_while_it_streams(pool: sqlx::PgPool) {
    let (app, uri) = channel_app(&pool, 10).await;
    let body = form(&[
        ("content", None, None, b"too big".to_vec()),
        (
            "files",
            Some("big.bin"),
            Some("application/octet-stream"),
            vec![7; 8 * 1024 * 1024],
        ),
    ]);
    let pulled = Arc::new(AtomicUsize::new(0));

    let (status, problem) = post(
        &app,
        &uri,
        "alice@test.example",
        &multipart(),
        trickled(body, pulled.clone()),
    )
    .await;

    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{problem}");
    assert_eq!(
        problem["detail"],
        format!("file exceeds maximum size of {MAX_FILE} bytes")
    );
    let read = pulled.load(Ordering::SeqCst);
    assert!(
        read <= MAX_FILE as usize + 2 * CHUNK,
        "read {read} bytes of an 8 MiB file with a {MAX_FILE}-byte limit"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn files_within_max_message_size_are_accepted_together(pool: sqlx::PgPool) {
    let (app, uri) = channel_app(&pool, 10).await;
    let file = vec![7; 60 * 1024];
    let body = form(&[
        ("content", None, None, b"two files".to_vec()),
        (
            "files",
            Some("a.bin"),
            Some("application/octet-stream"),
            file.clone(),
        ),
        (
            "files",
            Some("b.bin"),
            Some("application/octet-stream"),
            file,
        ),
    ]);

    let (status, msg) = post(
        &app,
        &uri,
        "alice@test.example",
        &multipart(),
        Body::from(body),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED, "{msg}");
    assert_eq!(msg["attachments"].as_array().map(Vec::len), Some(2));
}

#[sqlx::test(migrations = "../../migrations")]
async fn files_past_max_message_size_together_are_refused_while_they_stream(pool: sqlx::PgPool) {
    // Each file is within max_file_size; the three pass max_message_size.
    let (app, uri) = channel_app(&pool, 10).await;
    let file = vec![7; 60 * 1024];
    let body = form(&[
        ("content", None, None, b"three files".to_vec()),
        (
            "files",
            Some("a.bin"),
            Some("application/octet-stream"),
            file.clone(),
        ),
        (
            "files",
            Some("b.bin"),
            Some("application/octet-stream"),
            file.clone(),
        ),
        (
            "files",
            Some("c.bin"),
            Some("application/octet-stream"),
            file,
        ),
    ]);
    let pulled = Arc::new(AtomicUsize::new(0));

    let (status, problem) = post(
        &app,
        &uri,
        "alice@test.example",
        &multipart(),
        trickled(body, pulled.clone()),
    )
    .await;

    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{problem}");
    assert_eq!(
        problem["detail"],
        format!("the request body exceeds {MAX_MESSAGE} bytes")
    );
    assert!(pulled.load(Ordering::SeqCst) <= MAX_MESSAGE as usize + CHUNK);
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_limits_endpoint_reports_the_storage_settings(pool: sqlx::PgPool) {
    let (app, _uri) = channel_app(&pool, 4).await;

    let (status, limits) = app.get("/api/limits", "alice@test.example").await;

    assert_eq!(status, StatusCode::OK, "{limits}");
    assert_eq!(
        limits,
        serde_json::json!({
            "maxFileSize": MAX_FILE,
            "maxFilesPerMessage": 4,
            "maxMessageSize": MAX_MESSAGE,
        })
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_json_message_past_its_reader_limit_is_413(pool: sqlx::PgPool) {
    let (app, uri) = channel_app(&pool, 1).await;
    let content = "x".repeat(1024 * 1024);
    let body = serde_json::to_vec(&serde_json::json!({ "content": content })).unwrap();

    let (status, problem) = post(
        &app,
        &uri,
        "alice@test.example",
        "application/json",
        Body::from(body),
    )
    .await;

    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{problem}");
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_emoji_image_past_256_kib_is_refused_while_it_streams(pool: sqlx::PgPool) {
    let app = common::TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "admin", "admin").await;
    let body = form(&[
        ("shortcode", None, None, b"huge".to_vec()),
        (
            "image",
            Some("huge.png"),
            Some("image/png"),
            vec![7; 4 * 1024 * 1024],
        ),
    ]);
    let pulled = Arc::new(AtomicUsize::new(0));

    let (status, problem) = post(
        &app,
        "/api/admin/emojis",
        "admin@test.example",
        &multipart(),
        trickled(body, pulled.clone()),
    )
    .await;

    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{problem}");
    assert_eq!(problem["detail"], "emoji image must be under 256 KB");
    let read = pulled.load(Ordering::SeqCst);
    assert!(
        read <= 256 * 1024 + 2 * CHUNK,
        "read {read} bytes of a 4 MiB image with a 256 KiB limit"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_emoji_image_at_256_kib_is_accepted(pool: sqlx::PgPool) {
    let app = common::TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "admin", "admin").await;
    let body = form(&[
        ("shortcode", None, None, b"full".to_vec()),
        (
            "image",
            Some("full.png"),
            Some("image/png"),
            vec![7; 256 * 1024],
        ),
    ]);

    let (status, emoji) = post(
        &app,
        "/api/admin/emojis",
        "admin@test.example",
        &multipart(),
        Body::from(body),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED, "{emoji}");
}
