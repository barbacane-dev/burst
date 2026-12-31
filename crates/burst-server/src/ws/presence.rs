//! Who is online, shared by every node through the `ws_connections` table
//! (ADR-004): each open socket keeps a row there, and a sweep removes the rows
//! of a node that stopped without closing its sockets.

use std::time::Duration;

use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::AppState;
use crate::db::ws_connections;
use crate::ws::handler::{presence_event, push_and_broadcast};

/// Tells every node's clients that `user_id` is now `status`, `online` or
/// `offline`.
pub async fn announce(state: &AppState, user_id: Uuid, status: &str) {
    push_and_broadcast(
        &state.broker,
        &state.event_buffer,
        presence_event(user_id, status),
    )
    .await;
}

/// Sets the active-users gauge to the deployment's count, not this node's.
pub async fn update_gauge(state: &AppState) {
    match ws_connections::online_count(&state.db).await {
        Ok(count) => crate::metrics::set_active_users(count as f64),
        Err(e) => tracing::warn!(error = %e, "cannot count the users online"),
    }
}

/// Removes the expired connections and announces the users they leave
/// offline. Returns how many went offline.
pub async fn sweep(state: &AppState) -> Result<usize, sqlx::Error> {
    let offline = ws_connections::sweep(&state.db).await?;
    for user_id in &offline {
        announce(state, *user_id, "offline").await;
    }
    update_gauge(state).await;
    Ok(offline.len())
}

/// Runs [`sweep`] every [`ws_connections::REFRESH_SECS`] until shutdown. Every
/// node runs one; the delete hands each expired row to a single node.
pub fn spawn_sweeper(state: AppState, shutdown: CancellationToken) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let period = Duration::from_secs(ws_connections::REFRESH_SECS);
        loop {
            tokio::select! {
                () = tokio::time::sleep(period) => {}
                () = shutdown.cancelled() => return,
            }
            match sweep(&state).await {
                Ok(0) => {}
                Ok(offline) => tracing::info!(offline, "removed the connections of a stopped node"),
                Err(e) => tracing::warn!(error = %e, "presence sweep failed"),
            }
        }
    })
}
