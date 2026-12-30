//! Failed sign-ins (ADR-015), counted in this process.
//!
//! An account's failures count together, whether a sign-in names it by its
//! username or its email address. A device that signed in to the account
//! before counts apart, against the same limit, so failures from elsewhere do
//! not lock its owner out. A login that names no account counts as itself, so
//! a refusal says nothing about which accounts exist. Each node counts its own
//! attempts; the gateway limits attempts per client address.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Mutex;
use std::time::Duration;

use tokio::time::Instant;
use uuid::Uuid;

/// Devices and unknown logins tracked at once. Past it, expired windows are
/// dropped first, then the oldest. Accounts are never dropped while their
/// window runs: there are only as many as the instance has.
const MAX_TRACKED: usize = 10_000;

/// What a failed sign-in counts against.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Subject {
    /// An account, named by its username or its email address.
    Account(Uuid),
    /// An account, from the device holding a device token Burst gave it when
    /// it signed in: the token's MAC tells the device apart.
    Device(Uuid, [u8; 32]),
    /// A login that names no account, trimmed and lowercased.
    Unknown(String),
}

impl Subject {
    pub fn unknown(login: &str) -> Self {
        Self::Unknown(login.trim().to_lowercase())
    }
}

pub struct LoginThrottle {
    max_failures: u32,
    window: Duration,
    counts: Mutex<Counts>,
}

#[derive(Default)]
struct Counts {
    accounts: HashMap<Uuid, Window>,
    others: HashMap<Subject, Window>,
}

struct Window {
    started: Instant,
    failures: u32,
}

impl LoginThrottle {
    pub fn new(max_failures: u32, window: Duration) -> Self {
        Self {
            max_failures,
            window,
            counts: Mutex::new(Counts::default()),
        }
    }

    /// Starts a sign-in attempt for `subject`, counted as a failure until
    /// `clear` records its success. The check and the count are one step, so
    /// attempts made at the same time cannot all pass. `Err` holds the seconds
    /// until `subject` may try again.
    pub fn attempt(&self, subject: &Subject) -> Result<(), u64> {
        let mut counts = self.counts.lock().unwrap_or_else(|e| e.into_inner());
        match subject {
            Subject::Account(id) => self.attempt_in(&mut counts.accounts, id, None),
            other => self.attempt_in(&mut counts.others, other, Some(MAX_TRACKED)),
        }
    }

    /// Forgets the failures of `subject`, after it signs in.
    pub fn clear(&self, subject: &Subject) {
        let mut counts = self.counts.lock().unwrap_or_else(|e| e.into_inner());
        match subject {
            Subject::Account(id) => counts.accounts.remove(id),
            other => counts.others.remove(other),
        };
    }

    fn attempt_in<K: Clone + Eq + Hash>(
        &self,
        entries: &mut HashMap<K, Window>,
        key: &K,
        cap: Option<usize>,
    ) -> Result<(), u64> {
        let now = Instant::now();
        if let Some(window) = entries.get(key) {
            let elapsed = now.duration_since(window.started);
            if window.failures >= self.max_failures && elapsed < self.window {
                return Err((self.window - elapsed).as_secs_f64().ceil().max(1.0) as u64);
            }
        }
        if !entries.contains_key(key) && entries.len() >= cap.unwrap_or(MAX_TRACKED) {
            entries.retain(|_, w| now.duration_since(w.started) < self.window);
            if let Some(cap) = cap
                && entries.len() >= cap
                && let Some(oldest) = entries
                    .iter()
                    .min_by_key(|(_, w)| w.started)
                    .map(|(k, _)| k.clone())
            {
                entries.remove(&oldest);
            }
        }
        let window = entries.entry(key.clone()).or_insert(Window {
            started: now,
            failures: 0,
        });
        if now.duration_since(window.started) >= self.window {
            *window = Window {
                started: now,
                failures: 0,
            };
        }
        window.failures += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn throttle() -> LoginThrottle {
        LoginThrottle::new(3, Duration::from_secs(60))
    }

    fn account(n: u128) -> Subject {
        Subject::Account(Uuid::from_u128(n))
    }

    #[tokio::test(start_paused = true)]
    async fn attempts_count_until_they_succeed_so_parallel_ones_stop_at_the_limit() {
        let t = throttle();
        // Three attempts in flight at once, none answered yet.
        for _ in 0..3 {
            assert_eq!(t.attempt(&account(1)), Ok(()));
        }
        assert_eq!(t.attempt(&account(1)), Err(60), "the fourth waits");
        t.clear(&account(1));
        assert_eq!(t.attempt(&account(1)), Ok(()), "a success clears the count");
    }

    #[tokio::test(start_paused = true)]
    async fn the_attempt_past_the_limit_is_refused_until_the_window_ends() {
        let t = throttle();
        for _ in 0..3 {
            assert_eq!(t.attempt(&account(1)), Ok(()));
        }
        assert_eq!(t.attempt(&account(1)), Err(60));
        tokio::time::advance(Duration::from_secs(45)).await;
        assert_eq!(t.attempt(&account(1)), Err(15));
        tokio::time::advance(Duration::from_secs(15)).await;
        assert_eq!(t.attempt(&account(1)), Ok(()));
    }

    #[tokio::test(start_paused = true)]
    async fn an_attempt_after_the_window_starts_a_new_count() {
        let t = throttle();
        t.attempt(&account(1)).expect("first");
        t.attempt(&account(1)).expect("second");
        tokio::time::advance(Duration::from_secs(61)).await;
        for _ in 0..3 {
            assert_eq!(t.attempt(&account(1)), Ok(()), "a new window");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn unknown_logins_count_apart_whatever_their_case() {
        let t = throttle();
        for _ in 0..3 {
            t.attempt(&Subject::unknown("Nobody ")).expect("counted");
        }
        assert!(t.attempt(&Subject::unknown("nobody")).is_err());
        assert_eq!(t.attempt(&Subject::unknown("someone")), Ok(()));
        t.clear(&Subject::unknown("NOBODY"));
        assert_eq!(t.attempt(&Subject::unknown("nobody")), Ok(()));
    }

    #[tokio::test(start_paused = true)]
    async fn a_device_counts_apart_from_its_account() {
        let t = throttle();
        let laptop = Subject::Device(Uuid::from_u128(1), [1; 32]);
        let phone = Subject::Device(Uuid::from_u128(1), [2; 32]);
        for _ in 0..3 {
            t.attempt(&account(1)).expect("counted");
        }
        assert!(t.attempt(&account(1)).is_err(), "the account is locked");
        for _ in 0..3 {
            assert_eq!(t.attempt(&laptop), Ok(()), "not from the laptop");
        }
        assert!(t.attempt(&laptop).is_err(), "until it fails as often");
        assert_eq!(t.attempt(&phone), Ok(()));
        t.clear(&laptop);
        assert!(t.attempt(&account(1)).is_err(), "still locked");
    }

    #[tokio::test(start_paused = true)]
    async fn no_number_of_other_failures_drops_an_accounts_count() {
        let t = throttle();
        for _ in 0..3 {
            t.attempt(&account(0)).expect("counted");
        }
        for n in 1..=MAX_TRACKED as u128 {
            tokio::time::advance(Duration::from_millis(1)).await;
            t.attempt(&account(n)).expect("another account");
            t.attempt(&Subject::unknown(&format!("user{n}")))
                .expect("a login");
        }
        t.attempt(&Subject::Device(Uuid::from_u128(1), [0; 32]))
            .expect("past the cap");
        assert!(t.attempt(&account(0)).is_err(), "still counted");
    }

    #[tokio::test(start_paused = true)]
    async fn past_the_tracking_limit_the_oldest_unknown_login_is_dropped() {
        let t = LoginThrottle::new(1, Duration::from_secs(60));
        t.attempt(&Subject::unknown("first")).expect("counted");
        for n in 1..MAX_TRACKED {
            tokio::time::advance(Duration::from_millis(1)).await;
            t.attempt(&Subject::unknown(&format!("user{n}")))
                .expect("counted");
        }
        assert!(t.attempt(&Subject::unknown("first")).is_err());
        t.attempt(&Subject::unknown("one more")).expect("counted");
        assert!(t.attempt(&Subject::unknown("user1")).is_err(), "kept");
        assert_eq!(
            t.attempt(&Subject::unknown("first")),
            Ok(()),
            "the oldest was dropped"
        );
    }
}
