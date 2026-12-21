//! Group bindings (ADR-017): channel membership granted from the identity
//! provider's groups, at sign-in and whenever a binding changes, without ever
//! touching a membership added by hand.

mod common;

use axum::http::StatusCode;
use common::TestApp;
use serde_json::{Value, json};
use sqlx::PgPool;

fn id(username: &str) -> String {
    format!("{username}@test.example")
}

/// `username` signs in carrying `groups`, as the gateway presents them.
async fn sign_in(app: &TestApp, username: &str, groups: &str) {
    let (status, body) = app
        .request_with_headers(
            "GET",
            "/api/users/me",
            &id(username),
            &[("x-auth-consumer-groups", groups)],
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

async fn channel(app: &TestApp, slug: &str) -> String {
    let (status, body) = app
        .post(
            "/api/admin/channels",
            &id("root"),
            json!({ "name": slug, "slug": slug, "kind": "private" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["id"].as_str().expect("channel id").to_string()
}

async fn bind(app: &TestApp, channel: &str, group: &str, role: &str) -> String {
    let (status, body) = app
        .post(
            &format!("/api/admin/channels/{channel}/group-bindings"),
            &id("root"),
            json!({ "group": group, "role": role }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["id"].as_str().expect("binding id").to_string()
}

/// `user`'s membership of `channel`: its role and binding, if they belong.
async fn membership(app: &TestApp, channel: &str, user: &str) -> Option<(String, Value)> {
    let (status, body) = app
        .get(
            &format!("/api/admin/channels/{channel}/members/{user}"),
            &id("root"),
        )
        .await;
    match status {
        StatusCode::OK => Some((
            body["role"].as_str().expect("role").to_string(),
            body["bindingId"].clone(),
        )),
        StatusCode::NOT_FOUND => None,
        other => panic!("unexpected {other}: {body}"),
    }
}

async fn user_id(pool: &PgPool, username: &str) -> String {
    let user = burst_server::db::users::find_by_external_id(pool, &id(username))
        .await
        .expect("query")
        .expect("user");
    burst_core::id::format_user_id(user.id)
}

#[sqlx::test(migrations = "../../migrations")]
async fn signing_in_with_a_bound_group_joins_the_channel(pool: PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    let incidents = channel(&app, "incidents").await;
    let binding = bind(&app, &incidents, "sre", "moderator").await;

    sign_in(&app, "alice", "dev, sre").await;
    let alice = user_id(&pool, "alice").await;
    let (role, bound) = membership(&app, &incidents, &alice)
        .await
        .expect("a member");
    assert_eq!(role, "moderator");
    assert_eq!(bound, json!(binding));
}

#[sqlx::test(migrations = "../../migrations")]
async fn losing_the_group_leaves_the_bound_channel_and_only_that(pool: PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    let alice = burst_core::id::format_user_id(common::seed_user(&pool, "alice").await.id);
    let bound = channel(&app, "bound").await;
    let manual = channel(&app, "manual").await;
    bind(&app, &bound, "sre", "member").await;
    let (status, _) = app
        .post(
            &format!("/api/admin/channels/{manual}/members"),
            &id("root"),
            json!({ "userId": alice }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);

    sign_in(&app, "alice", "sre").await;
    assert!(membership(&app, &bound, &alice).await.is_some());

    sign_in(&app, "alice", "dev").await;
    assert!(
        membership(&app, &bound, &alice).await.is_none(),
        "the group is gone"
    );
    let (_, binding) = membership(&app, &manual, &alice)
        .await
        .expect("still a member");
    assert_eq!(binding, Value::Null, "added by hand");
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_new_binding_applies_at_once_to_users_already_seen_with_the_group(pool: PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    sign_in(&app, "alice", "sre").await;
    let alice = user_id(&pool, "alice").await;
    let oncall = channel(&app, "oncall").await;
    assert!(membership(&app, &oncall, &alice).await.is_none());

    bind(&app, &oncall, "sre", "member").await;
    assert!(
        membership(&app, &oncall, &alice).await.is_some(),
        "joined without signing in again"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn deleting_a_binding_keeps_what_another_binding_grants(pool: PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    let ops = channel(&app, "ops").await;
    let as_member = bind(&app, &ops, "sre", "member").await;
    let as_moderator = bind(&app, &ops, "oncall", "moderator").await;
    sign_in(&app, "alice", "sre,oncall").await;
    let alice = user_id(&pool, "alice").await;
    let (role, binding) = membership(&app, &ops, &alice).await.expect("a member");
    assert_eq!((role.as_str(), binding), ("moderator", json!(as_moderator)));

    let (status, _) = app
        .delete(
            &format!("/api/admin/channels/{ops}/group-bindings/{as_moderator}"),
            &id("root"),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (role, binding) = membership(&app, &ops, &alice)
        .await
        .expect("still a member");
    assert_eq!((role.as_str(), binding), ("member", json!(as_member)));

    let (status, _) = app
        .delete(
            &format!("/api/admin/channels/{ops}/group-bindings/{as_member}"),
            &id("root"),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(membership(&app, &ops, &alice).await.is_none());
}

#[sqlx::test(migrations = "../../migrations")]
async fn changing_a_bindings_role_changes_its_members(pool: PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    let ops = channel(&app, "ops").await;
    let binding = bind(&app, &ops, "sre", "member").await;
    sign_in(&app, "alice", "sre").await;
    let alice = user_id(&pool, "alice").await;

    let (status, body) = app
        .patch(
            &format!("/api/admin/channels/{ops}/group-bindings/{binding}"),
            &id("root"),
            json!({ "role": "moderator" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        membership(&app, &ops, &alice).await.expect("member").0,
        "moderator"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_binding_owns_its_memberships(pool: PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    let ops = channel(&app, "ops").await;
    bind(&app, &ops, "sre", "member").await;
    sign_in(&app, "alice", "sre").await;
    let alice = user_id(&pool, "alice").await;
    let member = format!("/api/admin/channels/{ops}/members/{alice}");

    let (status, _) = app.delete(&member, &id("root")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = app
        .patch(&member, &id("root"), json!({ "role": "moderator" }))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = app
        .delete(&format!("/api/channels/{ops}/members/me"), &id("alice"))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_membership_added_by_hand_is_never_touched(pool: PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    let alice = burst_core::id::format_user_id(common::seed_user(&pool, "alice").await.id);
    let ops = channel(&app, "ops").await;
    let (status, _) = app
        .post(
            &format!("/api/admin/channels/{ops}/members"),
            &id("root"),
            json!({ "userId": alice, "role": "moderator" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    bind(&app, &ops, "sre", "member").await;

    sign_in(&app, "alice", "sre").await;
    assert_eq!(
        membership(&app, &ops, &alice).await,
        Some(("moderator".to_string(), Value::Null))
    );
    sign_in(&app, "alice", "dev").await;
    assert_eq!(
        membership(&app, &ops, &alice).await,
        Some(("moderator".to_string(), Value::Null))
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_guest_is_bound_as_a_member_only(pool: PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    let gus =
        burst_core::id::format_user_id(common::seed_user_with_role(&pool, "gus", "guest").await.id);
    let ops = channel(&app, "ops").await;
    bind(&app, &ops, "contractors", "moderator").await;

    sign_in(&app, "gus", "contractors").await;
    assert_eq!(
        membership(&app, &ops, &gus).await.expect("member").0,
        "member"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn bindings_are_one_per_group_and_only_on_public_or_private_channels(pool: PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    common::seed_user(&pool, "alice").await;
    let bob = common::seed_user(&pool, "bob").await;
    let ops = channel(&app, "ops").await;
    bind(&app, &ops, "sre", "member").await;
    let bindings = format!("/api/admin/channels/{ops}/group-bindings");

    let (status, _) = app
        .post(&bindings, &id("root"), json!({ "group": "sre" }))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = app
        .post(
            &bindings,
            &id("root"),
            json!({ "group": "dev", "role": "owner" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, list) = app.get(&bindings, &id("root")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["items"].as_array().expect("items").len(), 1);

    let (_, dm) = app
        .post(
            "/api/dms",
            &id("alice"),
            json!({ "userId": burst_core::id::format_user_id(bob.id) }),
        )
        .await;
    let dm_id = dm["id"].as_str().expect("dm id");
    let (status, _) = app
        .post(
            &format!("/api/admin/channels/{dm_id}/group-bindings"),
            &id("root"),
            json!({ "group": "sre" }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
