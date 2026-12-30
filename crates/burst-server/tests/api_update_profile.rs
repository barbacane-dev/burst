mod common;

use axum::http::StatusCode;

#[sqlx::test(migrations = "../../migrations")]
async fn update_display_name(pool: sqlx::PgPool) {
    let user = common::seed_user(&pool, "alice").await;
    let app = common::TestApp::new(pool);
    let eid = user.external_id.as_deref().expect("external_id");

    let (status, body) = app
        .patch(
            "/api/users/me",
            eid,
            serde_json::json!({ "displayName": "Alice Updated" }),
        )
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["displayName"], "Alice Updated");
    assert_eq!(body["username"], "alice");
}

#[sqlx::test(migrations = "../../migrations")]
async fn update_email(pool: sqlx::PgPool) {
    let user = common::seed_user(&pool, "bob").await;
    let app = common::TestApp::new(pool);
    let eid = user.external_id.as_deref().expect("external_id");

    let (status, body) = app
        .patch(
            "/api/users/me",
            eid,
            serde_json::json!({ "email": "bob@newdomain.com" }),
        )
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["email"], "bob@newdomain.com");
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_email_address_is_shaped_like_one(pool: sqlx::PgPool) {
    let user = common::seed_user(&pool, "dana").await;
    let app = common::TestApp::new(pool);
    let eid = user.external_id.as_deref().expect("external_id");

    for bad in [
        "",
        "dana",
        "dana@localhost",
        "da na@example.org",
        "dana@erin@example.org",
    ] {
        let (status, body) = app
            .patch("/api/users/me", eid, serde_json::json!({ "email": bad }))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad:?}: {body}");
    }
    let (status, body) = app
        .patch(
            "/api/users/me",
            eid,
            serde_json::json!({ "email": " dana@example.org " }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["email"], "dana@example.org");
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_email_address_another_user_has_is_taken(pool: sqlx::PgPool) {
    let user = common::seed_user(&pool, "dana").await;
    common::seed_user(&pool, "erin").await;
    let app = common::TestApp::new(pool);
    let eid = user.external_id.as_deref().expect("external_id");

    let (status, body) = app
        .patch(
            "/api/users/me",
            eid,
            serde_json::json!({ "email": "erin@test.example" }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(
        body["detail"],
        "the email address 'erin@test.example' is taken"
    );
    let (status, body) = app
        .patch(
            "/api/users/me",
            eid,
            serde_json::json!({ "email": "dana@test.example" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "their own address: {body}");
}

#[sqlx::test(migrations = "../../migrations")]
async fn update_status_text(pool: sqlx::PgPool) {
    let user = common::seed_user(&pool, "carol").await;
    let app = common::TestApp::new(pool);
    let eid = user.external_id.as_deref().expect("external_id");

    let (status, body) = app
        .patch(
            "/api/users/me",
            eid,
            serde_json::json!({ "statusText": "On vacation" }),
        )
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["statusText"], "On vacation");
}

#[sqlx::test(migrations = "../../migrations")]
async fn update_multiple_fields(pool: sqlx::PgPool) {
    let user = common::seed_user(&pool, "dave").await;
    let app = common::TestApp::new(pool);
    let eid = user.external_id.as_deref().expect("external_id");

    let (status, body) = app
        .patch(
            "/api/users/me",
            eid,
            serde_json::json!({
                "displayName": "Dave New",
                "email": "dave@example.com",
                "statusText": "Busy"
            }),
        )
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["displayName"], "Dave New");
    assert_eq!(body["email"], "dave@example.com");
    assert_eq!(body["statusText"], "Busy");
}

#[sqlx::test(migrations = "../../migrations")]
async fn update_profile_unauthenticated(pool: sqlx::PgPool) {
    let app = common::TestApp::new(pool);

    let (status, _body) = app
        .request_no_auth(
            "PATCH",
            "/api/users/me",
            Some(serde_json::json!({ "displayName": "Hacker" })),
        )
        .await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
