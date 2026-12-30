//! Failed sign-ins per username (ADR-015), counted in this process.
//!
//! The key is the username as submitted, whether or not an account has it,
//! so a refusal says nothing about which accounts exist. Each node counts its
//! own attempts; the gateway limits attempts per client address.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use tokio::time::Instant;

/// Usernames tracked at once. Past it, expired windows are dropped first,
/// then the oldest.
const MAX_TRACKED: usize = 10_000;

pub struct LoginThrottle {
    max_failures: u32,
    window: Duration,
    entries: Mutex<HashMap<String, Window>>,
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
            entries: Mutex::new(HashMap::new()),
        }
    }

    /// The seconds until `login` may try again, when its window has used up
    /// its failures.
    pub fn retry_after(&self, login: &str) -> Option<u64> {
        let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        self.wait(&entries, &key(login))
    }

    /// Starts a sign-in attempt for `login`, counted as a failure until
    /// `clear` records its success. The check and the count are one step, so
    /// attempts made at the same time cannot all pass. `Err` holds the seconds
    /// until `login` may try again.
    pub fn attempt(&self, login: &str) -> Result<(), u64> {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let key = key(login);
        if let Some(secs) = self.wait(&entries, &key) {
            return Err(secs);
        }
        self.count(&mut entries, key);
        Ok(())
    }

    pub fn record_failure(&self, login: &str) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        self.count(&mut entries, key(login));
    }

    fn wait(&self, entries: &HashMap<String, Window>, key: &str) -> Option<u64> {
        let window = entries.get(key)?;
        let elapsed = window.started.elapsed();
        (window.failures >= self.max_failures && elapsed < self.window)
            .then(|| (self.window - elapsed).as_secs_f64().ceil().max(1.0) as u64)
    }

    fn count(&self, entries: &mut HashMap<String, Window>, key: String) {
        if !entries.contains_key(&key) && entries.len() >= MAX_TRACKED {
            entries.retain(|_, w| w.started.elapsed() < self.window);
            if entries.len() >= MAX_TRACKED
                && let Some(oldest) = entries
                    .iter()
                    .min_by_key(|(_, w)| w.started)
                    .map(|(k, _)| k.clone())
            {
                entries.remove(&oldest);
            }
        }
        let now = Instant::now();
        let window = entries.entry(key).or_insert(Window {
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
    }

    /// Forgets the failures of `login`, after it signs in.
    pub fn clear(&self, login: &str) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        entries.remove(&key(login));
    }
}

fn key(login: &str) -> String {
    login.trim().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn throttle() -> LoginThrottle {
        LoginThrottle::new(3, Duration::from_secs(60))
    }

    #[tokio::test(start_paused = true)]
    async fn attempts_count_until_they_succeed_so_parallel_ones_stop_at_the_limit() {
        let t = throttle();
        // Three attempts in flight at once, none answered yet.
        for _ in 0..3 {
            assert_eq!(t.attempt("alice"), Ok(()));
        }
        assert_eq!(t.attempt("alice"), Err(60), "the fourth waits");
        t.clear("alice");
        assert_eq!(t.attempt("alice"), Ok(()), "a success clears the count");
    }

    #[tokio::test(start_paused = true)]
    async fn the_failure_past_the_limit_is_refused_until_the_window_ends() {
        let t = throttle();
        for _ in 0..2 {
            t.record_failure("alice");
            assert_eq!(t.retry_after("alice"), None);
        }
        t.record_failure("alice");
        assert_eq!(t.retry_after("alice"), Some(60));

        tokio::time::advance(Duration::from_secs(45)).await;
        assert_eq!(t.retry_after("alice"), Some(15));
        tokio::time::advance(Duration::from_secs(15)).await;
        assert_eq!(t.retry_after("alice"), None);
    }

    #[tokio::test(start_paused = true)]
    async fn a_failure_after_the_window_starts_a_new_count() {
        let t = throttle();
        t.record_failure("alice");
        t.record_failure("alice");
        tokio::time::advance(Duration::from_secs(61)).await;
        t.record_failure("alice");
        t.record_failure("alice");
        assert_eq!(t.retry_after("alice"), None, "two failures in this window");
    }

    #[tokio::test(start_paused = true)]
    async fn usernames_count_apart_whatever_their_case_and_a_sign_in_clears_one() {
        let t = throttle();
        for _ in 0..3 {
            t.record_failure("Alice ");
        }
        assert!(t.retry_after("alice").is_some());
        assert_eq!(t.retry_after("bob"), None);
        t.clear("ALICE");
        assert_eq!(t.retry_after("alice"), None);
    }

    #[tokio::test(start_paused = true)]
    async fn past_the_tracking_limit_the_oldest_username_is_dropped() {
        let t = LoginThrottle::new(1, Duration::from_secs(60));
        t.record_failure("first");
        for n in 1..MAX_TRACKED {
            tokio::time::advance(Duration::from_millis(1)).await;
            t.record_failure(&format!("user{n}"));
        }
        assert!(t.retry_after("first").is_some());
        t.record_failure("one more");
        assert_eq!(t.retry_after("first"), None, "the oldest was dropped");
        assert!(t.retry_after("user1").is_some());
        assert!(t.retry_after("one more").is_some());
    }
}
