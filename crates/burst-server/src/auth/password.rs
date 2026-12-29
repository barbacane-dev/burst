//! Local account passwords (ADR-015): Argon2id with the library's default
//! memory, iterations and parallelism, stored as a PHC string.

use std::sync::LazyLock;

use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use rand::RngExt;
use tokio::sync::Semaphore;

/// Hashes and verifications running at once, one per CPU: each holds about
/// 19 MiB, so the requests past it wait for a turn instead of exhausting
/// memory.
static TURNS: LazyLock<Semaphore> =
    LazyLock::new(|| Semaphore::new(std::thread::available_parallelism().map_or(2, |n| n.get())));

/// The shortest password accepted, in characters. No composition rules.
pub const MIN_LENGTH: usize = 12;
/// The longest password accepted, in characters.
pub const MAX_LENGTH: usize = 256;

/// Why a password is refused as a new password.
pub fn check_new(password: &str) -> Result<(), String> {
    let length = password.chars().count();
    if length < MIN_LENGTH {
        return Err(format!("a password has at least {MIN_LENGTH} characters"));
    }
    if length > MAX_LENGTH {
        return Err(format!("a password has at most {MAX_LENGTH} characters"));
    }
    Ok(())
}

/// The PHC string of `password` with a random salt. CPU and memory bound: call
/// it from a blocking task.
pub fn hash(password: &str) -> Result<String, String> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|h| h.to_string())
        .map_err(|e| format!("cannot hash the password: {e}"))
}

/// Whether `password` matches `stored`, a PHC string. Without one, it still
/// verifies against a hash of a random password and answers false, so a
/// missing account costs the same time as a wrong password. CPU and memory
/// bound: call it from a blocking task.
pub fn verify(password: &str, stored: Option<&str>) -> bool {
    static DECOY: LazyLock<String> = LazyLock::new(|| {
        let random: [u8; 32] = rand::rng().random();
        hash(&hex::encode(random)).unwrap_or_default()
    });
    let (stored, real) = match stored {
        Some(s) => (s, true),
        None => (DECOY.as_str(), false),
    };
    let Ok(parsed) = PasswordHash::new(stored) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
        && real
}

/// `hash`, on a blocking thread, once a turn is free.
pub async fn hash_in_turn(password: String) -> Result<String, String> {
    in_turn(move || hash(&password))
        .await
        .map_err(|e| format!("cannot hash the password: {e}"))?
}

/// `verify`, on a blocking thread, once a turn is free.
pub async fn verify_in_turn(password: String, stored: Option<String>) -> Result<bool, String> {
    in_turn(move || verify(&password, stored.as_deref()))
        .await
        .map_err(|e| format!("cannot check the password: {e}"))
}

/// Runs `work` on a blocking thread once one of `TURNS` is free, holding it
/// until `work` returns.
async fn in_turn<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    let _turn = TURNS.acquire().await.map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn work_waits_for_a_turn_when_every_turn_is_taken() {
        let turns = std::thread::available_parallelism().map_or(2, |n| n.get());
        let all = TURNS.acquire_many(turns as u32).await.expect("every turn");
        let work = tokio::spawn(in_turn(|| 42));
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert!(!work.is_finished(), "no turn was free");
        drop(all);
        assert_eq!(work.await.expect("joined"), Ok(42));
    }

    #[test]
    fn a_hash_is_argon2id_and_verifies_only_its_password() {
        let stored = hash("correct horse battery").expect("hash");
        assert!(stored.starts_with("$argon2id$"), "{stored}");
        assert!(verify("correct horse battery", Some(&stored)));
        assert!(!verify("correct horse battery!", Some(&stored)));
        assert_ne!(
            hash("correct horse battery").expect("hash"),
            stored,
            "salted"
        );
    }

    #[test]
    fn without_a_stored_hash_nothing_verifies() {
        assert!(!verify("anything at all", None));
        assert!(!verify("", None));
    }

    #[test]
    fn a_stored_value_that_is_not_a_phc_string_verifies_nothing() {
        assert!(!verify("anything at all", Some("not a hash")));
    }

    #[test]
    fn new_passwords_need_twelve_to_256_characters() {
        assert!(check_new("elevenchars").is_err());
        assert!(check_new("twelve chars").is_ok());
        assert!(check_new("ééééééééééé").is_err(), "counted in characters");
        assert!(check_new(&"x".repeat(256)).is_ok());
        assert!(check_new(&"x".repeat(257)).is_err());
    }
}
