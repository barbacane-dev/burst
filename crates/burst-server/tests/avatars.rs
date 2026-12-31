//! Profile pictures: uploaded, served, replaced and removed, and kept when an
//! identity provider has a picture of its own.

mod common;

use std::io::Cursor;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use serde_json::Value;
use tower::ServiceExt;

fn auth(username: &str) -> String {
    format!("{username}@test.example")
}

fn image(format: ImageFormat, width: u32, height: u32) -> Vec<u8> {
    let picture = DynamicImage::ImageRgba8(RgbaImage::from_pixel(
        width,
        height,
        Rgba([200, 30, 90, 255]),
    ));
    let picture = match format {
        ImageFormat::Jpeg => DynamicImage::ImageRgb8(picture.to_rgb8()),
        _ => picture,
    };
    let mut out = Vec::new();
    picture
        .write_to(&mut Cursor::new(&mut out), format)
        .expect("encode");
    out
}

struct Answer {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    body: Vec<u8>,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

async fn send(
    app: &common::TestApp,
    method: &str,
    uri: &str,
    as_user: &str,
    content_type: Option<&str>,
    body: Vec<u8>,
) -> Answer {
    let mut builder = common::with_peer(Request::builder(), "127.0.0.1:54321")
        .method(method)
        .uri(uri)
        .header("x-auth-consumer", as_user);
    if let Some(content_type) = content_type {
        builder = builder.header("content-type", content_type);
    }
    let response = app
        .router
        .clone()
        .oneshot(builder.body(Body::from(body)).expect("request"))
        .await
        .expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body")
        .to_vec();
    Answer {
        status,
        headers,
        body,
    }
}

async fn upload(app: &common::TestApp, as_user: &str, content_type: &str, data: Vec<u8>) -> Answer {
    send(
        app,
        "PUT",
        "/api/users/me/avatar",
        &auth(as_user),
        Some(content_type),
        data,
    )
    .await
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_member_sets_a_picture_which_everyone_signed_in_sees(pool: sqlx::PgPool) {
    let app = common::TestApp::new(pool.clone());
    let alice = common::seed_user(&pool, "alice").await;
    common::seed_user(&pool, "bob").await;

    let set = upload(
        &app,
        "alice",
        "image/jpeg",
        image(ImageFormat::Jpeg, 640, 480),
    )
    .await;
    assert_eq!(
        set.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&set.body)
    );
    let url = set.json()["avatarUrl"]
        .as_str()
        .expect("avatarUrl")
        .to_string();
    let prefix = format!("/api/users/usr_{}/avatar?v=", alice.id);
    assert!(url.starts_with(&prefix), "{url}");

    let served = send(&app, "GET", &url, &auth("bob"), None, vec![]).await;
    assert_eq!(served.status, StatusCode::OK);
    assert_eq!(served.headers["content-type"], "image/png");
    assert_eq!(served.headers["x-content-type-options"], "nosniff");
    assert!(
        served.headers["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("sandbox")
    );
    let png = image::load_from_memory_with_format(&served.body, ImageFormat::Png).expect("a PNG");
    assert_eq!((png.width(), png.height()), (256, 256));

    let (_, me) = app.get("/api/users/me", &auth("alice")).await;
    assert_eq!(me["avatarUrl"], url.as_str());
}

#[sqlx::test(migrations = "../../migrations")]
async fn png_gif_and_webp_are_accepted(pool: sqlx::PgPool) {
    let app = common::TestApp::new(pool.clone());
    common::seed_user(&pool, "alice").await;
    for (format, content_type) in [
        (ImageFormat::Png, "image/png"),
        (ImageFormat::Gif, "image/gif"),
        (ImageFormat::WebP, "image/webp"),
    ] {
        let set = upload(&app, "alice", content_type, image(format, 300, 300)).await;
        assert_eq!(
            set.status,
            StatusCode::OK,
            "{content_type}: {}",
            String::from_utf8_lossy(&set.body)
        );
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn what_is_not_a_picture_is_refused(pool: sqlx::PgPool) {
    let app = common::TestApp::new(pool.clone());
    common::seed_user(&pool, "alice").await;

    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"/>"#.to_vec();
    for (content_type, data) in [
        ("image/svg+xml", svg.clone()),
        ("image/png", svg),
        ("application/octet-stream", image(ImageFormat::Png, 10, 10)),
        ("image/png", b"not an image".to_vec()),
    ] {
        let refused = upload(&app, "alice", content_type, data).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{content_type}");
    }
    let too_large = upload(&app, "alice", "image/png", vec![0u8; 1024 * 1024 + 1]).await;
    assert_eq!(too_large.status, StatusCode::PAYLOAD_TOO_LARGE);

    let (_, me) = app.get("/api/users/me", &auth("alice")).await;
    assert!(me["avatarUrl"].is_null());
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_new_picture_replaces_the_old_one_which_is_gone(pool: sqlx::PgPool) {
    let app = common::TestApp::new(pool.clone());
    common::seed_user(&pool, "alice").await;
    let first = upload(
        &app,
        "alice",
        "image/png",
        image(ImageFormat::Png, 100, 100),
    )
    .await
    .json();
    let first = first["avatarUrl"].as_str().unwrap().to_string();

    let mut other = image(ImageFormat::Png, 100, 100);
    other = {
        let mut picture = image::load_from_memory(&other).unwrap().to_rgba8();
        picture.put_pixel(0, 0, Rgba([0, 0, 0, 255]));
        let mut out = Vec::new();
        DynamicImage::ImageRgba8(picture)
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .unwrap();
        out
    };
    let second = upload(&app, "alice", "image/png", other).await.json();
    let second = second["avatarUrl"].as_str().unwrap().to_string();
    assert_ne!(first, second, "a new picture is a new address");

    assert_eq!(
        send(&app, "GET", &second, &auth("alice"), None, vec![])
            .await
            .status,
        StatusCode::OK
    );
    let stored: Vec<_> = walk(&app.state.config.storage.local_path, "avatars");
    assert_eq!(
        stored.len(),
        1,
        "the replaced picture is deleted: {stored:?}"
    );
}

fn walk(root: &str, under: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut stack = vec![std::path::Path::new(root).join(under)];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                stack.push(entry.path());
            } else {
                found.push(entry.path().display().to_string());
            }
        }
    }
    found
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_member_removes_their_picture(pool: sqlx::PgPool) {
    let app = common::TestApp::new(pool.clone());
    common::seed_user(&pool, "alice").await;
    let url = upload(&app, "alice", "image/png", image(ImageFormat::Png, 50, 50))
        .await
        .json()["avatarUrl"]
        .as_str()
        .unwrap()
        .to_string();

    let removed = send(
        &app,
        "DELETE",
        "/api/users/me/avatar",
        &auth("alice"),
        None,
        vec![],
    )
    .await;
    assert_eq!(removed.status, StatusCode::OK);
    assert!(removed.json()["avatarUrl"].is_null());
    assert_eq!(
        send(&app, "GET", &url, &auth("alice"), None, vec![])
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert!(walk(&app.state.config.storage.local_path, "avatars").is_empty());
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_identity_providers_picture_does_not_replace_an_uploaded_one(pool: sqlx::PgPool) {
    let app = common::TestApp::new(pool.clone());
    common::seed_user(&pool, "alice").await;
    let claims = r#"{"picture":"https://idp.example/pictures/alice.png"}"#;
    // Without an upload, the provider's picture is the user's.
    assert_eq!(
        app_get_with_claims(&app, claims).await["avatarUrl"],
        "https://idp.example/pictures/alice.png"
    );

    let url = upload(&app, "alice", "image/png", image(ImageFormat::Png, 50, 50))
        .await
        .json()["avatarUrl"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        app_get_with_claims(&app, claims).await["avatarUrl"],
        url.as_str(),
        "the upload stays at the next sign-in"
    );

    send(
        &app,
        "DELETE",
        "/api/users/me/avatar",
        &auth("alice"),
        None,
        vec![],
    )
    .await;
    assert_eq!(
        app_get_with_claims(&app, claims).await["avatarUrl"],
        "https://idp.example/pictures/alice.png"
    );
}

async fn app_get_with_claims(app: &common::TestApp, claims: &str) -> Value {
    let (status, body) = app
        .request_with_headers(
            "GET",
            "/api/users/me",
            &auth("alice"),
            &[("x-auth-claims", claims)],
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

#[sqlx::test(migrations = "../../migrations")]
async fn no_picture_answers_404(pool: sqlx::PgPool) {
    let app = common::TestApp::new(pool.clone());
    let alice = common::seed_user(&pool, "alice").await;
    for path in [
        format!("/api/users/usr_{}/avatar", alice.id),
        format!("/api/users/usr_{}/avatar", uuid::Uuid::now_v7()),
        "/api/users/not-an-id/avatar".to_string(),
    ] {
        assert_eq!(
            send(&app, "GET", &path, &auth("alice"), None, vec![])
                .await
                .status,
            StatusCode::NOT_FOUND,
            "{path}"
        );
    }
}
