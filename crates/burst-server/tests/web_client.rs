//! The web client merged with the API, as `main` serves them: API routes keep
//! precedence, and the client takes every other path.

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use burst_server::config::WebConfig;
use burst_server::web::{Web, router};
use tower::ServiceExt;

async fn get(app: &axum::Router, path: &str) -> (StatusCode, String, String) {
    let response = app
        .clone()
        .oneshot(Request::get(path).body(Body::empty()).expect("request"))
        .await
        .expect("response");
    let status = response.status();
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    (
        status,
        content_type,
        String::from_utf8_lossy(&body).into_owned(),
    )
}

#[tokio::test]
async fn the_web_client_answers_beside_the_api() {
    // None of these requests reaches the database.
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://burst@127.0.0.1:1/burst")
        .expect("lazy pool");
    let app = common::TestApp::new(pool);
    let dir = tempfile::tempdir().expect("dir");
    std::fs::write(dir.path().join("index.html"), "<title>Burst</title>").expect("index");
    let web = Web::from_config(
        &WebConfig {
            root: Some(dir.path().to_string_lossy().into_owned()),
            oidc_client_id: Some("burst-web".into()),
            ..WebConfig::default()
        },
        &burst_server::config::LocalAccountsConfig::default(),
    )
    .expect("web");
    let served = app.router.clone().merge(router(web));

    let (status, _, body) = get(&served, "/channels/ch_0192").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("<title>Burst</title>"));

    let (status, _, body) = get(&served, "/env.js").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains(r#""OIDC_CLIENT_ID":"burst-web""#), "{body}");

    // An API route still answers as the API, before any database access.
    let (status, content_type, _) = get(&served, "/api/users/me").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(content_type, "application/problem+json");

    let (status, content_type, _) = get(&served, "/api/no-such-route").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(content_type, "application/problem+json");
}
