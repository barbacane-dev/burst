//! Presence shared by every node through `ws_connections` (ADR-004).

mod common;

use burst_server::db::ws_connections;
use burst_server::ws::ServerEvent;
use sqlx::PgPool;
use uuid::Uuid;

fn id() -> Uuid {
    burst_core::id::new_id()
}

async fn user(pool: &PgPool, name: &str) -> Uuid {
    common::seed_user(pool, name).await.id
}

/// The row a stopped node leaves: past its expiry.
async fn expired(pool: &PgPool, user_id: Uuid) {
    sqlx::query(
        "INSERT INTO ws_connections (connection_id, user_id, seen_until) \
         VALUES ($1, $2, now() - interval '1 second')",
    )
    .bind(id())
    .bind(user_id)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_first_connection_comes_online_and_a_second_on_another_node_does_not(pool: PgPool) {
    let alice = user(&pool, "alice").await;
    assert!(ws_connections::connect(&pool, id(), alice).await.unwrap());
    assert!(!ws_connections::connect(&pool, id(), alice).await.unwrap());
}

#[sqlx::test(migrations = "../../migrations")]
async fn closing_one_of_two_connections_keeps_the_user_online(pool: PgPool) {
    let alice = user(&pool, "alice").await;
    let (here, there) = (id(), id());
    ws_connections::connect(&pool, here, alice).await.unwrap();
    ws_connections::connect(&pool, there, alice).await.unwrap();

    assert!(
        !ws_connections::disconnect(&pool, here, alice)
            .await
            .unwrap()
    );
    assert_eq!(
        ws_connections::online_among(&pool, &[alice]).await.unwrap(),
        vec![alice]
    );
    assert!(
        ws_connections::disconnect(&pool, there, alice)
            .await
            .unwrap()
    );
    assert!(
        ws_connections::online_among(&pool, &[alice])
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_expired_connection_does_not_count(pool: PgPool) {
    let alice = user(&pool, "alice").await;
    expired(&pool, alice).await;
    assert!(
        ws_connections::online_among(&pool, &[alice])
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(ws_connections::online_count(&pool).await.unwrap(), 0);
    assert!(
        ws_connections::connect(&pool, id(), alice).await.unwrap(),
        "only an expired row was left, so a new connection comes online"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_refresh_keeps_a_connection_and_restores_one_swept_away(pool: PgPool) {
    let alice = user(&pool, "alice").await;
    let socket = id();
    ws_connections::refresh(&pool, socket, alice).await.unwrap();
    assert_eq!(
        ws_connections::online_among(&pool, &[alice]).await.unwrap(),
        vec![alice]
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn online_count_counts_users_across_their_connections(pool: PgPool) {
    let (alice, bob) = (user(&pool, "alice").await, user(&pool, "bob").await);
    ws_connections::connect(&pool, id(), alice).await.unwrap();
    ws_connections::connect(&pool, id(), alice).await.unwrap();
    ws_connections::connect(&pool, id(), bob).await.unwrap();
    assert_eq!(ws_connections::online_count(&pool).await.unwrap(), 2);
}

/// A node that stops leaves rows behind; another node's sweep removes them and
/// announces the users left with no connection, so nobody stays online.
#[sqlx::test(migrations = "../../migrations")]
async fn the_sweep_announces_offline_only_those_left_with_no_connection(pool: PgPool) {
    let app = common::TestApp::new(pool.clone());
    let (alice, bob) = (user(&pool, "alice").await, user(&pool, "bob").await);
    expired(&pool, alice).await;
    expired(&pool, bob).await;
    ws_connections::connect(&pool, id(), bob).await.unwrap();

    let mut rx = app.state.broker.subscribe();
    let offline = burst_server::ws::presence::sweep(&app.state).await.unwrap();
    assert_eq!(offline, 1);

    let mut announced = Vec::new();
    while let Ok(event) = rx.try_recv() {
        if let ServerEvent::PresenceUpdate {
            user_id, status, ..
        } = event
        {
            announced.push((user_id, status));
        }
    }
    assert_eq!(
        announced,
        vec![(format!("usr_{alice}"), "offline".to_string())]
    );
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM ws_connections")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 1, "only bob's live connection remains");
}
