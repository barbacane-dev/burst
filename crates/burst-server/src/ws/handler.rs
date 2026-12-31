use std::collections::HashSet;
use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Query, State, WebSocketUpgrade};
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use serde::Deserialize;
use uuid::Uuid;

use crate::AppState;
use crate::db;
use crate::error::ApiError;
use crate::ws::{ClientEvent, EventBuffer, ServerEvent};
use burst_core::id::{format_channel_id, format_user_id, parse_prefixed_id};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WsQuery {
    pub last_event_id: Option<String>,
    /// The bearer token in `oidc` mode (RFC 6750 §2.3): a browser cannot set
    /// headers on a WebSocket upgrade.
    #[serde(rename = "access_token")]
    pub access_token: Option<String>,
}

pub async fn ws_handler(
    ws: WebSocketUpgrade,
    axum::extract::ConnectInfo(peer): axum::extract::ConnectInfo<std::net::SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<WsQuery>,
    State(state): State<AppState>,
) -> Result<impl IntoResponse, ApiError> {
    let auth = crate::auth::authenticate(
        &state,
        &headers,
        Some(peer.ip()),
        query.access_token.as_deref(),
    )
    .await?;
    let credential = Credential {
        user_id: auth.user.id,
        session_id: auth.session_id,
        api_key: auth.api_key,
    };

    let last_event_id = query
        .last_event_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok());

    Ok(ws.on_upgrade(move |socket| handle_socket(socket, state, credential, last_event_id)))
}

/// What the socket was opened with, checked again while it stays open.
#[derive(Debug, Clone, Copy)]
struct Credential {
    user_id: Uuid,
    session_id: Option<Uuid>,
    api_key: Option<Uuid>,
}

/// The close code of a socket whose credential no longer holds.
const POLICY_VIOLATION: u16 = 1008;

async fn handle_socket(
    mut socket: WebSocket,
    state: AppState,
    credential: Credential,
    last_event_id: Option<Uuid>,
) {
    let user_id = credential.user_id;
    crate::metrics::ws_connection_opened();
    let mut activity = Activity::new();

    // ── Load channel memberships for filtering ────────────────────────────────
    let mut channel_ids: HashSet<Uuid> =
        match db::channels::channel_ids_for_user(&state.db, user_id).await {
            Ok(ids) => ids.into_iter().collect(),
            Err(e) => {
                tracing::error!(user_id = %user_id, error = %e, "failed to load memberships");
                return;
            }
        };

    // ── Gap-fill on reconnect ─────────────────────────────────────────────────
    if let Some(last_id) = last_event_id {
        gap_fill(
            &mut socket,
            &state.event_buffer,
            last_id,
            user_id,
            &channel_ids,
        )
        .await;
    }

    // ── Subscribe to broadcast ────────────────────────────────────────────────
    let mut rx = state.broker.subscribe();

    // ── Presence: mark online, for every node ─────────────────────────────────
    // After subscribing: these are database writes, and an event published
    // before the subscription would never reach this socket.
    match db::ws_connections::connect(&state.db, activity.connection_id, user_id).await {
        Ok(true) => crate::ws::presence::announce(&state, user_id, "online").await,
        Ok(false) => {}
        Err(e) => {
            tracing::warn!(user_id = %user_id, error = %e, "cannot record a socket's connection")
        }
    }
    crate::ws::presence::update_gauge(&state).await;

    // ── Credential checks: sign-out, deactivation, revocation ───────────────
    let period = std::time::Duration::from_secs(state.config.websocket.session_check_secs);
    let mut session_check = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
    session_check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    // ── Presence: keep this connection counted while it is open ──────────────
    let refresh = std::time::Duration::from_secs(db::ws_connections::REFRESH_SECS);
    let mut presence_refresh =
        tokio::time::interval_at(tokio::time::Instant::now() + refresh, refresh);
    presence_refresh.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    // ── Main event loop ───────────────────────────────────────────────────────
    loop {
        tokio::select! {
            msg = socket.recv() => {
                match msg {
                    Some(Ok(Message::Text(text))) => {
                        handle_client_message(
                            &text, user_id, &state, &channel_ids, &mut activity,
                        ).await;
                    }
                    Some(Ok(Message::Ping(data))) => {
                        if socket.send(Message::Pong(data)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    _ => {}
                }
            }
            event = rx.recv() => {
                match event {
                    Ok(ev) => {
                        // Keep membership set current: when this user joins a new channel
                        // (e.g. a freshly created DM), add it so subsequent events are forwarded.
                        if let ServerEvent::ChannelJoined { user_id: uid_str, channel_id: ch_str, .. } = &ev
                            && let (Some(uid), Some(ch_id)) = (
                                parse_prefixed_id(uid_str, "usr_").or_else(|| Uuid::parse_str(uid_str).ok()),
                                parse_prefixed_id(ch_str, "ch_").or_else(|| Uuid::parse_str(ch_str).ok()),
                            )
                            && uid == user_id
                        {
                            channel_ids.insert(ch_id);
                        }
                        if should_forward(&ev, user_id, &channel_ids) {
                            let text = match serde_json::to_string(&ev) {
                                Ok(t) => t,
                                Err(_) => continue,
                            };
                            if socket.send(Message::Text(text.into())).await.is_err() {
                                break;
                            }
                        }
                        // Forwarded first, so the departing user learns of it,
                        // then dropped, so nothing more from that channel follows.
                        if let Some(ch_id) = left_channel(&ev, user_id) {
                            channel_ids.remove(&ch_id);
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        // We dropped events — tell client to re-fetch via REST
                        let _ = socket
                            .send(Message::Text(r#"{"type":"gap_fill_needed"}"#.into()))
                            .await;
                    }
                    Err(_) => break,
                }
            }
            _ = presence_refresh.tick() => {
                if let Err(e) = db::ws_connections::refresh(&state.db, activity.connection_id, user_id).await {
                    tracing::warn!(user_id = %user_id, error = %e, "cannot refresh a socket's connection");
                }
            }
            _ = session_check.tick() => {
                match crate::auth::still_holds(
                    &state,
                    credential.user_id,
                    credential.session_id,
                    credential.api_key,
                )
                .await
                {
                    Ok(true) => {}
                    Ok(false) => {
                        let close_frame = axum::extract::ws::CloseFrame {
                            code: POLICY_VIOLATION,
                            reason: "the session has ended".into(),
                        };
                        let _ = socket.send(Message::Close(Some(close_frame))).await;
                        break;
                    }
                    // The database is out of reach: the socket stays open
                    // until a check can be made.
                    Err(e) => {
                        tracing::warn!(user_id = %user_id, error = %e, "cannot check a socket's credential");
                    }
                }
            }
            // Graceful shutdown: send Close(1001) and exit the loop.
            () = state.shutdown.cancelled() => {
                let close_frame = axum::extract::ws::CloseFrame {
                    code: 1001,
                    reason: "server shutting down".into(),
                };
                let _ = socket.send(Message::Close(Some(close_frame))).await;
                break;
            }
        }
    }

    // ── Cleanup: mark offline ─────────────────────────────────────────────────
    crate::metrics::ws_connection_closed();
    activity.close(&state, user_id).await;
    match db::ws_connections::disconnect(&state.db, activity.connection_id, user_id).await {
        Ok(true) => crate::ws::presence::announce(&state, user_id, "offline").await,
        Ok(false) => {}
        // The row expires and the sweep announces the user offline.
        Err(e) => {
            tracing::warn!(user_id = %user_id, error = %e, "cannot remove a socket's connection")
        }
    }
    crate::ws::presence::update_gauge(&state).await;
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// What the socket's client last reported of its activity, and when Burst last
/// recorded it.
struct Activity {
    connection_id: Uuid,
    active: bool,
    recorded_at: Option<tokio::time::Instant>,
}

impl Activity {
    /// A client repeating that it is active is recorded at most this often; it
    /// repeats every 30 seconds, and a record holds for 75.
    const REFRESH: std::time::Duration = std::time::Duration::from_secs(20);
    /// Any report is recorded at most this often, so a client toggling fast
    /// cannot turn its socket into a stream of database writes.
    const MIN_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);

    fn new() -> Self {
        Self {
            connection_id: burst_core::id::new_id(),
            active: false,
            recorded_at: None,
        }
    }

    /// Clears the record of a closing socket, however recent the last one.
    async fn close(&mut self, state: &AppState, user_id: Uuid) {
        if self.active {
            self.recorded_at = None;
            self.report(state, user_id, false).await;
        }
    }

    async fn report(&mut self, state: &AppState, user_id: Uuid, active: bool) {
        let now = tokio::time::Instant::now();
        let since = self.recorded_at.map(|at| now.duration_since(at));
        let due = match (self.active, active) {
            // Nothing recorded to clear.
            (false, false) => false,
            (true, true) => since.is_none_or(|since| since >= Self::REFRESH),
            _ => since.is_none_or(|since| since >= Self::MIN_INTERVAL),
        };
        if !due {
            return;
        }
        let result = if active {
            db::client_activity::mark_active(&state.db, self.connection_id, user_id).await
        } else {
            db::client_activity::mark_inactive(&state.db, self.connection_id).await
        };
        match result {
            Ok(()) => {
                self.active = active;
                self.recorded_at = Some(now);
            }
            Err(e) => {
                tracing::warn!(user_id = %user_id, error = %e, "cannot record client activity")
            }
        }
    }
}

async fn handle_client_message(
    text: &str,
    user_id: Uuid,
    state: &AppState,
    memberships: &HashSet<Uuid>,
    activity: &mut Activity,
) {
    let event: ClientEvent = match serde_json::from_str(text) {
        Ok(e) => e,
        Err(_) => return,
    };

    match event {
        ClientEvent::Heartbeat => {} // keep-alive, no action needed
        ClientEvent::Activity { active } => activity.report(state, user_id, active).await,
        ClientEvent::TypingStart { channel_id } => {
            let Some(ch_id) =
                parse_prefixed_id(&channel_id, "ch_").or_else(|| Uuid::parse_str(&channel_id).ok())
            else {
                return;
            };
            if memberships.contains(&ch_id) {
                let ev = ServerEvent::TypingStart {
                    event_id: burst_core::id::new_id().to_string(),
                    channel_id: format_channel_id(ch_id),
                    user_id: format_user_id(user_id),
                };
                push_and_broadcast(&state.broker, &state.event_buffer, ev).await;
            }
        }
        ClientEvent::TypingStop { channel_id } => {
            let Some(ch_id) =
                parse_prefixed_id(&channel_id, "ch_").or_else(|| Uuid::parse_str(&channel_id).ok())
            else {
                return;
            };
            if memberships.contains(&ch_id) {
                let ev = ServerEvent::TypingStop {
                    event_id: burst_core::id::new_id().to_string(),
                    channel_id: format_channel_id(ch_id),
                    user_id: format_user_id(user_id),
                };
                push_and_broadcast(&state.broker, &state.event_buffer, ev).await;
            }
        }
    }
}

/// The channel `user_id` has just left, if `event` says so.
fn left_channel(event: &ServerEvent, user_id: Uuid) -> Option<Uuid> {
    let ServerEvent::ChannelLeft {
        user_id: uid,
        channel_id,
        ..
    } = event
    else {
        return None;
    };
    let uid = parse_prefixed_id(uid, "usr_").or_else(|| Uuid::parse_str(uid).ok())?;
    if uid != user_id {
        return None;
    }
    parse_prefixed_id(channel_id, "ch_").or_else(|| Uuid::parse_str(channel_id).ok())
}

fn should_forward(event: &ServerEvent, self_user_id: Uuid, memberships: &HashSet<Uuid>) -> bool {
    // A notification belongs to one member and reaches no one else.
    if let ServerEvent::NotificationCreated { recipient_id, .. } = event {
        return parse_prefixed_id(recipient_id, "usr_")
            .or_else(|| Uuid::parse_str(recipient_id).ok())
            == Some(self_user_id);
    }

    // Typing events are not sent back to the sender
    match event {
        ServerEvent::TypingStart { user_id, .. } | ServerEvent::TypingStop { user_id, .. } => {
            if let Ok(uid) = Uuid::parse_str(user_id.trim_start_matches("usr_"))
                && uid == self_user_id
            {
                return false;
            }
        }
        _ => {}
    }

    // Channel-scoped events require membership
    if let Some(ch_id_str) = event.channel_id() {
        let ch_id = parse_prefixed_id(ch_id_str, "ch_").or_else(|| Uuid::parse_str(ch_id_str).ok());
        return ch_id.map(|id| memberships.contains(&id)).unwrap_or(false);
    }

    // Presence events go to everyone
    true
}

async fn gap_fill(
    socket: &mut WebSocket,
    buffer: &Arc<EventBuffer>,
    last_event_id: Uuid,
    user_id: Uuid,
    memberships: &HashSet<Uuid>,
) {
    match buffer.events_since(last_event_id).await {
        Some(events) => {
            for ev in events {
                if should_forward(&ev, user_id, memberships) {
                    let text = match serde_json::to_string(&ev) {
                        Ok(t) => t,
                        Err(_) => continue,
                    };
                    if socket.send(Message::Text(text.into())).await.is_err() {
                        return;
                    }
                }
            }
        }
        None => {
            // last_event_id not in buffer — tell client to re-fetch
            let _ = socket
                .send(Message::Text(r#"{"type":"gap_fill_needed"}"#.into()))
                .await;
        }
    }
}

pub async fn push_and_broadcast(
    broker: &crate::ws::Broker,
    buffer: &Arc<EventBuffer>,
    event: ServerEvent,
) {
    let key = Uuid::parse_str(event.event_id()).unwrap_or_else(|_| burst_core::id::new_id());
    buffer.push(key, event.clone()).await;
    broker.publish(event);
}

pub(crate) fn presence_event(user_id: Uuid, status: &str) -> ServerEvent {
    ServerEvent::PresenceUpdate {
        event_id: burst_core::id::new_id().to_string(),
        user_id: format_user_id(user_id),
        status: status.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notification(recipient: Uuid, channel: Uuid) -> ServerEvent {
        ServerEvent::NotificationCreated {
            notification_id: "n".into(),
            recipient_id: format_user_id(recipient),
            channel_id: format_channel_id(channel),
            message_id: "msg_x".into(),
            reason: "message".into(),
            author_name: "alice".into(),
            channel_name: None,
            preview: String::new(),
        }
    }

    #[test]
    fn a_notification_reaches_its_recipient() {
        let (me, channel) = (Uuid::from_u128(1), Uuid::from_u128(9));
        let members = HashSet::from([channel]);
        assert!(should_forward(&notification(me, channel), me, &members));
    }

    #[test]
    fn a_notification_does_not_reach_another_member_of_the_channel() {
        let (me, other, channel) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(9));
        let members = HashSet::from([channel]);
        assert!(
            !should_forward(&notification(other, channel), me, &members),
            "membership of the channel must not be enough to receive someone else's notification"
        );
    }
}

#[cfg(test)]
mod left_channel_tests {
    use super::*;

    fn left(user: Uuid, channel: Uuid) -> ServerEvent {
        ServerEvent::ChannelLeft {
            event_id: "e".into(),
            channel_id: format_channel_id(channel),
            user_id: format_user_id(user),
        }
    }

    #[test]
    fn a_socket_drops_a_channel_its_own_user_left() {
        let (me, channel) = (Uuid::from_u128(1), Uuid::from_u128(9));
        assert_eq!(left_channel(&left(me, channel), me), Some(channel));
    }

    #[test]
    fn someone_else_leaving_changes_nothing_for_this_socket() {
        let (me, other, channel) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(9));
        assert_eq!(left_channel(&left(other, channel), me), None);
    }

    #[test]
    fn the_departing_user_is_still_told_before_the_channel_is_dropped() {
        // Forwarding is decided against the membership as it stands, which
        // still includes the channel, so the user's client can react.
        let (me, channel) = (Uuid::from_u128(1), Uuid::from_u128(9));
        let members = HashSet::from([channel]);
        assert!(should_forward(&left(me, channel), me, &members));
    }
}
