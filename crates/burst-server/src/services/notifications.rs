//! Delivering the recipients `burst_core::notify` picks for a new message:
//! to their open clients, and by web push to the browsers of those using none
//! (ADR-019).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use futures_util::StreamExt;
use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::AppState;
use crate::db;
use crate::push::{self, Push};
use crate::ws::ServerEvent;
use burst_core::notify::{self, Preference, Reason};

/// The most of a message a notification carries, in characters.
const PREVIEW_CHARS: usize = 200;

/// Notifies the members of `channel_id` who should hear about a new message.
///
/// Runs after the message is persisted and broadcast, so a failure here is
/// logged rather than returned: the message exists either way, and failing the
/// request would invite a retry that posts it twice.
pub async fn notify_new_message(
    state: &AppState,
    channel_id: Uuid,
    message: &db::messages::MessageRow,
    mentioned: &HashSet<Uuid>,
) {
    if let Err(e) = deliver(state, channel_id, message, mentioned).await {
        tracing::error!(
            channel_id = %channel_id,
            message_id = %message.id,
            error = %e,
            "failed to deliver notifications"
        );
    }
}

async fn deliver(
    state: &AppState,
    channel_id: Uuid,
    message: &db::messages::MessageRow,
    mentioned: &HashSet<Uuid>,
) -> Result<(), sqlx::Error> {
    let members: Vec<(Uuid, Preference)> = db::channels::list_members(&state.db, channel_id)
        .await?
        .into_iter()
        .map(|m| (m.user_id, Preference::parse(&m.notify)))
        .collect();

    let mut recipients = notify::recipients(&members, message.user_id, mentioned);
    if recipients.is_empty() {
        return Ok(());
    }

    // Do not disturb holds a notification back entirely; the message still
    // counts as unread and a mention is still recorded.
    let ids: Vec<Uuid> = recipients.iter().map(|(user, _)| *user).collect();
    let now = jiff::Timestamp::now();
    let quiet: HashSet<Uuid> = db::users::do_not_disturb_of(&state.db, &ids)
        .await?
        .into_iter()
        .filter(|(_, dnd)| dnd.quiet_until(now).is_some())
        .map(|(user, _)| user)
        .collect();
    recipients.retain(|(user, _)| !quiet.contains(user));
    if recipients.is_empty() {
        return Ok(());
    }

    let author_name = db::users::find_by_id(&state.db, message.user_id)
        .await?
        .map(|u| u.display_name)
        .unwrap_or_default();
    let channel_name = db::channels::find_by_id(&state.db, channel_id)
        .await?
        .and_then(|c| c.name);
    let preview = preview(&message.content);

    if let Some(push) = state.push.clone() {
        let job = PushJob {
            recipients: recipients.clone(),
            title: title(&author_name, channel_name.as_deref()),
            preview: preview.clone(),
            channel_id,
            message_id: message.id,
            thread_id: message.thread_id,
        };
        let pool = state.db.clone();
        // Off the request: push services answer in their own time.
        tokio::spawn(async move {
            if let Err(e) = push_to_browsers(&pool, &push, job).await {
                tracing::error!(error = %e, "failed to send push notifications");
            }
        });
    }

    for (recipient, reason) in recipients {
        let event = ServerEvent::NotificationCreated {
            notification_id: burst_core::id::new_id().to_string(),
            recipient_id: burst_core::id::format_user_id(recipient),
            channel_id: burst_core::id::format_channel_id(channel_id),
            message_id: burst_core::id::format_message_id(message.id),
            reason: reason.as_str().to_string(),
            author_name: author_name.clone(),
            channel_name: channel_name.clone(),
            preview: preview.clone(),
        };
        // Published, not buffered: see `ServerEvent::NotificationCreated`.
        state.broker.publish(event);
    }
    Ok(())
}

/// How many pushes are in flight at once for one message.
const PUSH_CONCURRENCY: usize = 16;

struct PushJob {
    recipients: Vec<(Uuid, Reason)>,
    title: String,
    preview: String,
    channel_id: Uuid,
    message_id: Uuid,
    thread_id: Option<Uuid>,
}

/// What the service worker shows (`ui/sw/sw.js`).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PushPayload<'a> {
    title: &'a str,
    body: &'a str,
    /// Notifications sharing a tag replace each other: one per channel, as
    /// the open client shows them.
    tag: &'a str,
    channel_id: &'a str,
    message_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    thread_id: Option<&'a str>,
}

/// "Alice in #general", or just "Alice" for a direct message, as the open
/// client titles its notifications.
fn title(author: &str, channel: Option<&str>) -> String {
    match channel {
        Some(channel) => format!("{author} in #{channel}"),
        None => author.to_string(),
    }
}

/// The notification's text: the message preview, or, without message text, the
/// reason alone.
fn push_body(preview: &str, reason: Reason, message_text: bool) -> &str {
    match (message_text, reason) {
        (true, _) if !preview.is_empty() => preview,
        (true, _) => "sent a file",
        (false, Reason::Mention) => "mentioned you",
        (false, Reason::Message) => "sent a message",
    }
}

/// Pushes the notification to the browsers of the recipients with no client
/// in use; one in use shows it already.
async fn push_to_browsers(
    pool: &PgPool,
    push: &Arc<Push>,
    job: PushJob,
) -> Result<(), sqlx::Error> {
    let ids: Vec<Uuid> = job.recipients.iter().map(|(user, _)| *user).collect();
    let active: HashSet<Uuid> = db::client_activity::active_among(pool, &ids)
        .await?
        .into_iter()
        .collect();
    let away: Vec<Uuid> = ids
        .into_iter()
        .filter(|user| !active.contains(user))
        .collect();
    if !active.is_empty() {
        tracing::debug!(skipped = active.len(), "no push to members using a client");
    }
    if away.is_empty() {
        return Ok(());
    }
    let subscriptions = db::push_subscriptions::list_delivering(pool, &away).await?;
    if subscriptions.is_empty() {
        return Ok(());
    }

    let reasons: HashMap<Uuid, Reason> = job.recipients.iter().copied().collect();
    let channel_id = burst_core::id::format_channel_id(job.channel_id);
    let message_id = burst_core::id::format_message_id(job.message_id);
    let thread_id = job.thread_id.map(burst_core::id::format_message_id);
    // 32 hex digits: within the 32 base64url characters a topic may have.
    let topic = job.channel_id.simple().to_string();
    let message_text = push.config().message_text;

    futures_util::stream::iter(subscriptions)
        .for_each_concurrent(PUSH_CONCURRENCY, |subscription| {
            let reason = reasons.get(&subscription.user_id).copied().unwrap_or(Reason::Message);
            let payload = serde_json::to_vec(&PushPayload {
                title: &job.title,
                body: push_body(&job.preview, reason, message_text),
                tag: &channel_id,
                channel_id: &channel_id,
                message_id: &message_id,
                thread_id: thread_id.as_deref(),
            });
            let topic = &topic;
            async move {
                let Ok(payload) = payload else { return };
                let message = push::Message {
                    payload: &payload,
                    topic: Some(topic),
                };
                match push.send(&subscription, &message).await {
                    push::Outcome::Delivered => {
                        tracing::debug!(subscription_id = %subscription.id, "push delivered");
                    }
                    push::Outcome::Gone => {
                        tracing::info!(subscription_id = %subscription.id, "push subscription gone");
                        if let Err(e) = db::push_subscriptions::delete(pool, subscription.id).await {
                            tracing::warn!(error = %e, "cannot delete a push subscription");
                        }
                    }
                    push::Outcome::Failed(reason) => {
                        tracing::warn!(subscription_id = %subscription.id, %reason, "push not delivered");
                    }
                }
            }
        })
        .await;
    Ok(())
}

/// The start of a message, cut on a character boundary.
fn preview(content: &str) -> String {
    let mut chars = content.chars();
    let head: String = chars.by_ref().take(PREVIEW_CHARS).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

#[cfg(test)]
mod tests {
    use super::preview;

    #[test]
    fn a_short_message_is_whole() {
        assert_eq!(preview("hello"), "hello");
    }

    #[test]
    fn a_long_message_is_cut_and_marked() {
        let long = "a".repeat(250);
        let out = preview(&long);
        assert_eq!(out.chars().count(), 201);
        assert!(out.ends_with('…'));
    }

    #[test]
    fn cutting_respects_multibyte_characters() {
        let long = "é".repeat(300);
        let out = preview(&long);
        assert_eq!(out.chars().count(), 201);
    }

    #[test]
    fn exactly_the_limit_is_not_marked() {
        let exact = "b".repeat(200);
        assert_eq!(preview(&exact), exact);
    }
}
