//! Group bindings (ADR-017): channel membership granted from the identity
//! provider's groups.
//!
//! A membership a binding granted records the binding. Reconciling a user
//! joins the channels their groups are bound to, with the strongest role any
//! binding gives, and leaves the bound channels none does. Memberships added
//! by hand are never touched.

use std::collections::HashMap;

use burst_core::permissions::InstanceRole;
use uuid::Uuid;

use crate::AppState;
use crate::db;
use crate::db::group_bindings::GroupBindingRow;
use crate::ws::ServerEvent;

/// The public form of a binding's ID.
pub fn format_id(id: Uuid) -> String {
    format!("gb_{id}")
}

/// What a request to remove a bound membership, or to change its role, is
/// told: the binding owns it, and the next sync would undo the change.
pub const OWNED_BY_BINDING: &str =
    "this membership comes from a group binding; change the binding or the user's groups";

/// Sorts and deduplicates groups, so two lists compare equal whatever the
/// order the identity provider sent them in.
pub fn normalize(groups: &[String]) -> Vec<String> {
    let mut groups: Vec<String> = groups
        .iter()
        .map(|g| g.trim().to_string())
        .filter(|g| !g.is_empty())
        .collect();
    groups.sort();
    groups.dedup();
    groups
}

/// Records `groups` as `user`'s and reconciles their bound memberships, when
/// the groups differ from those Burst last saw.
pub async fn sync_user(
    state: &AppState,
    user: &db::users::UserRow,
    groups: &[String],
) -> Result<(), sqlx::Error> {
    let groups = normalize(groups);
    let stored = db::group_bindings::user_groups(&state.db, user.id).await?;
    if stored.as_deref() == Some(groups.as_slice()) {
        return Ok(());
    }
    db::group_bindings::set_user_groups(&state.db, user.id, &groups).await?;
    reconcile(state, user, &groups, None).await
}

/// Applies the bindings of `group_name` to every user known to carry it, after
/// a binding of it is created or changed.
pub async fn apply_group(state: &AppState, group_name: &str) -> Result<(), sqlx::Error> {
    for user_id in db::group_bindings::users_in_group(&state.db, group_name).await? {
        reconcile_known(state, user_id, None).await?;
    }
    Ok(())
}

/// Reconciles every user `binding` granted a membership to as if it did not
/// exist, ahead of deleting it: a membership another binding also grants moves
/// to it, and the rest are removed.
pub async fn release(state: &AppState, binding: &GroupBindingRow) -> Result<(), sqlx::Error> {
    for user_id in db::group_bindings::users_granted_by(&state.db, binding.id).await? {
        reconcile_known(state, user_id, Some(binding.id)).await?;
    }
    Ok(())
}

async fn reconcile_known(
    state: &AppState,
    user_id: Uuid,
    except: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    let Some(user) = db::users::find_by_id(&state.db, user_id).await? else {
        return Ok(());
    };
    let groups = db::group_bindings::user_groups(&state.db, user_id)
        .await?
        .unwrap_or_default();
    reconcile(state, &user, &groups, except).await
}

/// Brings `user`'s bound memberships in line with `groups`, ignoring the
/// binding `except` names.
async fn reconcile(
    state: &AppState,
    user: &db::users::UserRow,
    groups: &[String],
    except: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    let bindings = db::group_bindings::for_groups(&state.db, groups).await?;
    let wanted = wanted_memberships(
        bindings.iter().filter(|b| Some(b.id) != except),
        InstanceRole::parse(&user.role) == InstanceRole::Guest,
    );
    let held: HashMap<Uuid, db::group_bindings::MembershipRow> =
        db::group_bindings::memberships(&state.db, user.id)
            .await?
            .into_iter()
            .map(|m| (m.channel_id, m))
            .collect();

    for (&channel, &(role, binding)) in &wanted {
        match held.get(&channel) {
            None => {
                if db::group_bindings::grant(&state.db, channel, user.id, role, binding).await? {
                    joined(state, channel, user.id).await;
                }
            }
            // A bound membership follows its bindings.
            Some(m) if m.binding_id.is_some() => {
                if m.role != role || m.binding_id != Some(binding) {
                    db::group_bindings::regrant(&state.db, channel, user.id, role, binding).await?;
                    if m.role != role {
                        updated(state, channel).await;
                    }
                }
            }
            // Added by hand: left as it is.
            Some(_) => {}
        }
    }
    for m in held.values() {
        if m.binding_id.is_some()
            && !wanted.contains_key(&m.channel_id)
            && db::group_bindings::revoke(&state.db, m.channel_id, user.id).await?
        {
            left(state, m.channel_id, user.id).await;
        }
    }
    Ok(())
}

/// For each channel `bindings` name, the role and binding a user gets: the
/// strongest role, from the first binding giving it, and never more than
/// `member` for a guest.
fn wanted_memberships<'a>(
    bindings: impl Iterator<Item = &'a GroupBindingRow>,
    guest: bool,
) -> HashMap<Uuid, (&'a str, Uuid)> {
    let mut wanted: HashMap<Uuid, (&str, Uuid)> = HashMap::new();
    for b in bindings {
        let role = if guest { "member" } else { b.role.as_str() };
        let entry = wanted.entry(b.channel_id).or_insert((role, b.id));
        if role == "moderator" && entry.0 == "member" {
            *entry = (role, b.id);
        }
    }
    wanted
}

async fn joined(state: &AppState, channel: Uuid, user: Uuid) {
    crate::services::broadcast(
        state,
        ServerEvent::ChannelJoined {
            event_id: burst_core::id::new_id().to_string(),
            channel_id: burst_core::id::format_channel_id(channel),
            user_id: burst_core::id::format_user_id(user),
        },
    )
    .await;
}

async fn left(state: &AppState, channel: Uuid, user: Uuid) {
    crate::services::broadcast(
        state,
        ServerEvent::ChannelLeft {
            event_id: burst_core::id::new_id().to_string(),
            channel_id: burst_core::id::format_channel_id(channel),
            user_id: burst_core::id::format_user_id(user),
        },
    )
    .await;
}

async fn updated(state: &AppState, channel: Uuid) {
    crate::services::broadcast(
        state,
        ServerEvent::ChannelUpdated {
            event_id: burst_core::id::new_id().to_string(),
            channel_id: burst_core::id::format_channel_id(channel),
        },
    )
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding(id: u128, channel: u128, role: &str) -> GroupBindingRow {
        GroupBindingRow {
            id: Uuid::from_u128(id),
            channel_id: Uuid::from_u128(channel),
            group_name: format!("g{id}"),
            role: role.into(),
            created_by: Uuid::nil(),
            created_at: jiff::Timestamp::now().into(),
        }
    }

    #[test]
    fn groups_compare_equal_whatever_their_order() {
        let a = normalize(&["sre".into(), "dev".into(), "sre".into(), " ".into()]);
        let b = normalize(&["dev".into(), "sre".into()]);
        assert_eq!(a, b);
        assert_eq!(a, vec!["dev".to_string(), "sre".to_string()]);
    }

    #[test]
    fn the_strongest_role_wins_and_the_first_binding_breaks_ties() {
        let bindings = [
            binding(1, 10, "member"),
            binding(2, 10, "moderator"),
            binding(3, 10, "moderator"),
            binding(4, 20, "member"),
            binding(5, 20, "member"),
        ];
        let wanted = wanted_memberships(bindings.iter(), false);
        assert_eq!(
            wanted[&Uuid::from_u128(10)],
            ("moderator", Uuid::from_u128(2))
        );
        assert_eq!(wanted[&Uuid::from_u128(20)], ("member", Uuid::from_u128(4)));
    }

    #[test]
    fn a_guest_is_only_ever_a_member() {
        let bindings = [binding(1, 10, "moderator")];
        let wanted = wanted_memberships(bindings.iter(), true);
        assert_eq!(wanted[&Uuid::from_u128(10)].0, "member");
    }
}
