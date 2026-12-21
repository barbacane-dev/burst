//! API keys: what they look like, and how they are stored (ADR-017).
//!
//! A key is `burst_` followed by 64 hex digits, 256 random bits. Only its
//! SHA-256 is stored: the key has too much entropy for a slow hash to add
//! anything, and the digest lets authentication look it up directly.

use rand::RngExt;
use sha2::{Digest, Sha256};

/// Every key starts with this, which tells a key from an identity provider's
/// token before any lookup.
pub const PREFIX: &str = "burst_";

/// How many leading characters of a key are kept to name it, `burst_` and the
/// first eight digits.
const SHOWN: usize = PREFIX.len() + 8;

pub struct NewKey {
    /// The key itself, shown once.
    pub secret: String,
    /// Its first characters, kept to tell it apart from the bot's other keys.
    pub prefix: String,
    pub hash: Vec<u8>,
}

pub fn generate() -> NewKey {
    let bytes: [u8; 32] = rand::rng().random();
    let secret = format!("{PREFIX}{}", hex::encode(bytes));
    NewKey {
        prefix: secret[..SHOWN].to_string(),
        hash: hash(&secret),
        secret,
    }
}

pub fn hash(secret: &str) -> Vec<u8> {
    Sha256::digest(secret.as_bytes()).to_vec()
}

pub fn looks_like_key(token: &str) -> bool {
    token.starts_with(PREFIX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_the_prefix_and_256_random_bits_in_hex() {
        let key = generate();
        assert!(key.secret.starts_with("burst_"));
        assert_eq!(key.secret.len(), 6 + 64);
        assert!(key.secret[6..].chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(key.prefix, key.secret[..14]);
        assert_eq!(key.hash, hash(&key.secret));
        assert_ne!(generate().secret, key.secret);
    }

    #[test]
    fn only_burst_keys_look_like_keys() {
        assert!(looks_like_key(&generate().secret));
        assert!(!looks_like_key("eyJhbGciOiJFUzI1NiJ9.e30.sig"));
    }
}
