//! What a declarative client manages through the admin API (ADR-017): any
//! public or private channel's configuration without membership, single reads
//! for every managed resource, idempotent archiving, and the version endpoint.

mod common;

use axum::http::StatusCode;
use common::TestApp;
use serde_json::{Value, json};

/// The identity header value of a seeded user.
fn id(username: &str) -> String {
    format!("{username}@test.example")
}

/// A private channel `owner` creates through the regular API.
async fn private_channel(app: &TestApp, owner: &str, name: &str) -> String {
    let (status, body) = app
        .post(
            "/api/channels",
            &id(owner),
            json!({ "name": name, "kind": "private" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["id"].as_str().expect("channel id").to_string()
}

fn member_ids(body: &Value) -> Vec<(String, String)> {
    body["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|m| {
            (
                m["userId"].as_str().unwrap_or_default().to_string(),
                m["role"].as_str().unwrap_or_default().to_string(),
            )
        })
        .collect()
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_admin_reads_a_private_channel_and_its_members_without_joining(pool: sqlx::PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    let alice = common::seed_user(&pool, "alice").await;
    let channel = private_channel(&app, "alice", "secret-project").await;

    // The regular path still hides it from an admin who is not a member.
    let (status, _) = app
        .get(&format!("/api/channels/{channel}"), &id("root"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, body) = app
        .get(&format!("/api/admin/channels/{channel}"), &id("root"))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["kind"], "private");

    let (status, body) = app
        .get(
            &format!("/api/admin/channels/{channel}/members"),
            &id("root"),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        member_ids(&body),
        vec![(
            burst_core::id::format_user_id(alice.id),
            "owner".to_string()
        )]
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_channel_the_admin_creates_has_no_members_and_is_audited(pool: sqlx::PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;

    let (status, body) = app
        .post(
            "/api/admin/channels",
            &id("root"),
            json!({ "name": "Incidents", "slug": "incidents", "kind": "private" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let channel = body["id"].as_str().expect("id").to_string();

    let (_, members) = app
        .get(
            &format!("/api/admin/channels/{channel}/members"),
            &id("root"),
        )
        .await;
    assert!(member_ids(&members).is_empty(), "{members}");

    let (status, _) = app
        .post(
            "/api/admin/channels",
            &id("root"),
            json!({ "name": "Incidents again", "slug": "incidents", "kind": "private" }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (_, log) = app.get("/api/admin/audit-log", &id("root")).await;
    let actions: Vec<&str> = log["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|e| e["action"].as_str())
        .collect();
    assert!(actions.contains(&"channel.created"), "{log}");
}

#[sqlx::test(migrations = "../../migrations")]
async fn members_are_added_read_changed_and_removed(pool: sqlx::PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    common::seed_user(&pool, "alice").await;
    let bob = common::seed_user(&pool, "bob").await;
    let channel = private_channel(&app, "alice", "ops").await;
    let bob_id = burst_core::id::format_user_id(bob.id);
    let member = format!("/api/admin/channels/{channel}/members/{bob_id}");

    let (status, body) = app
        .post(
            &format!("/api/admin/channels/{channel}/members"),
            &id("root"),
            json!({ "userId": bob_id, "role": "moderator" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["role"], "moderator");

    let (status, body) = app.get(&member, &id("root")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["role"], "moderator");

    let (status, _) = app
        .post(
            &format!("/api/admin/channels/{channel}/members"),
            &id("root"),
            json!({ "userId": bob_id }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "an existing member is a conflict"
    );

    let (status, body) = app
        .patch(&member, &id("root"), json!({ "role": "member" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["role"], "member");

    let (status, _) = app.delete(&member, &id("root")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = app.get(&member, &id("root")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_owner_keeps_their_place_and_a_guest_does_not_moderate(pool: sqlx::PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    let alice = common::seed_user(&pool, "alice").await;
    let gus = common::seed_user_with_role(&pool, "gus", "guest").await;
    let channel = private_channel(&app, "alice", "ops").await;
    let owner = format!(
        "/api/admin/channels/{channel}/members/{}",
        burst_core::id::format_user_id(alice.id)
    );

    let (status, _) = app
        .patch(&owner, &id("root"), json!({ "role": "member" }))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = app.delete(&owner, &id("root")).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, _) = app
        .post(
            &format!("/api/admin/channels/{channel}/members"),
            &id("root"),
            json!({ "userId": burst_core::id::format_user_id(gus.id), "role": "moderator" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = "../../migrations")]
async fn direct_messages_are_not_workspace_configuration(pool: sqlx::PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    common::seed_user(&pool, "alice").await;
    let bob = common::seed_user(&pool, "bob").await;

    let (status, dm) = app
        .post(
            "/api/dms",
            &id("alice"),
            json!({ "userId": burst_core::id::format_user_id(bob.id) }),
        )
        .await;
    assert!(status.is_success(), "{dm}");
    let dm_id = dm["id"].as_str().expect("dm id");

    let (status, _) = app
        .get(&format!("/api/admin/channels/{dm_id}"), &id("root"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = app
        .get(&format!("/api/admin/channels/{dm_id}/members"), &id("root"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "../../migrations")]
async fn only_admins_reach_channel_configuration(pool: sqlx::PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user(&pool, "alice").await;
    let channel = private_channel(&app, "alice", "ops").await;

    let (status, _) = app
        .get(&format!("/api/admin/channels/{channel}"), &id("alice"))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = app
        .post(
            "/api/admin/channels",
            &id("alice"),
            json!({ "name": "mine" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = "../../migrations")]
async fn bots_and_emoji_are_read_one_at_a_time(pool: sqlx::PgPool) {
    let app = TestApp::new(pool.clone());
    let root = common::seed_user_with_role(&pool, "root", "admin").await;
    let alice = common::seed_user(&pool, "alice").await;

    let (status, bot) = app
        .post(
            "/api/admin/bots",
            &id("root"),
            json!({ "username": "deploy-bot", "displayName": "Deploy Bot" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{bot}");
    let bot_id = bot["id"].as_str().expect("bot id");
    let (status, body) = app
        .get(&format!("/api/admin/bots/{bot_id}"), &id("root"))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["username"], "deploy-bot");

    // A person is not a bot.
    let person = burst_core::id::format_user_id(alice.id);
    let (status, _) = app
        .get(&format!("/api/admin/bots/{person}"), &id("root"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let emoji = burst_core::id::new_id();
    burst_server::db::custom_emojis::create(&pool, emoji, "party", "emojis/party.png", root.id)
        .await
        .expect("emoji");
    let (status, body) = app
        .get(&format!("/api/admin/emojis/{emoji}"), &id("root"))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["shortcode"], "party");
    let (status, _) = app
        .get(
            &format!("/api/admin/emojis/{}", burst_core::id::new_id()),
            &id("root"),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// A declarative client archives on destroy and may retry: archiving twice, or
/// unarchiving an active channel, succeeds without change.
#[sqlx::test(migrations = "../../migrations")]
async fn archiving_is_idempotent(pool: sqlx::PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    common::seed_user(&pool, "alice").await;
    let channel = private_channel(&app, "alice", "ops").await;
    let admin_channel = format!("/api/admin/channels/{channel}");

    for archived in [true, true, false, false] {
        let (status, body) = app
            .patch(
                &admin_channel,
                &id("root"),
                json!({ "isArchived": archived }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "isArchived={archived}: {body}");
        assert_eq!(body["isArchived"], archived, "{body}");
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_version_endpoint_reports_the_release_and_the_api(pool: sqlx::PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user(&pool, "alice").await;

    let (status, body) = app.get("/api/version", &id("alice")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(body["apiVersion"], burst_server::api::version::API_VERSION);

    let (status, _) = app.request_no_auth("GET", "/api/version", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_admin_renames_a_channel_without_joining_it(pool: sqlx::PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    common::seed_user(&pool, "alice").await;
    let bob = common::seed_user(&pool, "bob").await;
    let channel = private_channel(&app, "alice", "ops").await;
    let admin_channel = format!("/api/admin/channels/{channel}");

    let (status, body) = app
        .patch(
            &admin_channel,
            &id("root"),
            json!({ "name": "Operations", "topic": "Pager rotation" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["name"], "Operations");
    assert_eq!(body["topic"], "Pager rotation");
    // Still not a member: the regular path keeps hiding the channel.
    let (status, _) = app
        .get(&format!("/api/channels/{channel}"), &id("root"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = app
        .patch(&admin_channel, &id("root"), json!({ "name": "  " }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (_, dm) = app
        .post(
            "/api/dms",
            &id("alice"),
            json!({ "userId": burst_core::id::format_user_id(bob.id) }),
        )
        .await;
    let dm_id = dm["id"].as_str().expect("dm id");
    let (status, _) = app
        .patch(
            &format!("/api/admin/channels/{dm_id}"),
            &id("root"),
            json!({ "name": "Renamed DM" }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_admin_manages_webhooks_on_channels_it_does_not_belong_to(pool: sqlx::PgPool) {
    let app = TestApp::new(pool.clone());
    common::seed_user_with_role(&pool, "root", "admin").await;
    common::seed_user_with_role(&pool, "ingrid", "integrator").await;
    let (_, created) = app
        .post(
            "/api/admin/channels",
            &id("root"),
            json!({ "name": "Alerts", "kind": "private" }),
        )
        .await;
    let channel = created["id"].as_str().expect("channel id").to_string();
    let webhooks = format!("/api/channels/{channel}/webhooks");

    let (status, body) = app
        .post(
            &webhooks,
            &id("root"),
            json!({ "name": "alertmanager", "kind": "incoming" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, body) = app.get(&webhooks, &id("root")).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // An integrator still needs to belong to the channel.
    let (status, _) = app.get(&webhooks, &id("ingrid")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let missing = format!(
        "/api/channels/{}/webhooks",
        burst_core::id::format_channel_id(burst_core::id::new_id())
    );
    let (status, _) = app.get(&missing, &id("root")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
