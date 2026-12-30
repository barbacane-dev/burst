//! Message encryption for Web Push (RFC 8291), in the `aes128gcm` content
//! coding (RFC 8188) with a single record.

use aws_lc_rs::aead::{AES_128_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use aws_lc_rs::agreement::{self, ECDH_P256, PrivateKey, UnparsedPublicKey};
use aws_lc_rs::hkdf::{self, HKDF_SHA256, KeyType, Salt};
use aws_lc_rs::rand::{SecureRandom, SystemRandom};

/// The record size the header declares. The payload is one record.
const RECORD_SIZE: u32 = 4096;
/// An uncompressed P-256 point.
pub const PUBLIC_KEY_LEN: usize = 65;
pub const AUTH_SECRET_LEN: usize = 16;
const SALT_LEN: usize = 16;
const TAG_LEN: usize = 16;
/// Salt, record size, key id length and the application server's key.
const HEADER_LEN: usize = SALT_LEN + 4 + 1 + PUBLIC_KEY_LEN;
/// The largest body push services must accept (RFC 8030 §7.2).
const MAX_BODY: usize = 4096;
/// The longest plaintext that fits: the body less the header, the padding
/// delimiter and the authentication tag.
pub const MAX_PLAINTEXT: usize = MAX_BODY - HEADER_LEN - 1 - TAG_LEN;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum EncryptError {
    #[error("the subscription's public key is not an uncompressed P-256 point")]
    PublicKey,
    #[error("the subscription's authentication secret is not 16 bytes")]
    AuthSecret,
    #[error("the payload is {0} bytes, more than {MAX_PLAINTEXT}")]
    TooLarge(usize),
    #[error("encryption failed")]
    Crypto,
}

/// Whether `bytes` is an uncompressed point on P-256, as a browser's
/// subscription key must be.
pub fn is_public_key(bytes: &[u8]) -> bool {
    bytes.len() == PUBLIC_KEY_LEN
        && bytes[0] == 0x04
        && agreement::ParsedPublicKey::try_from(&UnparsedPublicKey::new(&ECDH_P256, bytes)).is_ok()
}

/// `plaintext` encrypted for the browser holding the private half of
/// `ua_public`, with its authentication secret `auth_secret`: the body of a
/// push message, sent with `Content-Encoding: aes128gcm`.
pub fn encrypt(
    plaintext: &[u8],
    ua_public: &[u8],
    auth_secret: &[u8],
) -> Result<Vec<u8>, EncryptError> {
    let as_private = PrivateKey::generate(&ECDH_P256).map_err(|_| EncryptError::Crypto)?;
    let mut salt = [0u8; SALT_LEN];
    SystemRandom::new()
        .fill(&mut salt)
        .map_err(|_| EncryptError::Crypto)?;
    encrypt_with(plaintext, ua_public, auth_secret, &as_private, &salt)
}

/// `encrypt` with the application server's key pair and the salt given, for
/// the test vector of RFC 8291 Appendix A.
fn encrypt_with(
    plaintext: &[u8],
    ua_public: &[u8],
    auth_secret: &[u8],
    as_private: &PrivateKey,
    salt: &[u8; SALT_LEN],
) -> Result<Vec<u8>, EncryptError> {
    if ua_public.len() != PUBLIC_KEY_LEN || ua_public[0] != 0x04 {
        return Err(EncryptError::PublicKey);
    }
    if auth_secret.len() != AUTH_SECRET_LEN {
        return Err(EncryptError::AuthSecret);
    }
    if plaintext.len() > MAX_PLAINTEXT {
        return Err(EncryptError::TooLarge(plaintext.len()));
    }
    let as_public = as_private
        .compute_public_key()
        .map_err(|_| EncryptError::Crypto)?;
    let as_public = as_public.as_ref();

    let ikm = agreement::agree(
        as_private,
        UnparsedPublicKey::new(&ECDH_P256, ua_public),
        EncryptError::PublicKey,
        |ecdh_secret| {
            let key_info = [b"WebPush: info\0".as_slice(), ua_public, as_public].concat();
            expand(
                &Salt::new(HKDF_SHA256, auth_secret).extract(ecdh_secret),
                &key_info,
                32,
            )
        },
    )?;
    let prk = Salt::new(HKDF_SHA256, salt).extract(&ikm);
    let cek = expand(&prk, b"Content-Encoding: aes128gcm\0", 16)?;
    let nonce = expand(&prk, b"Content-Encoding: nonce\0", 12)?;

    let key =
        LessSafeKey::new(UnboundKey::new(&AES_128_GCM, &cek).map_err(|_| EncryptError::Crypto)?);
    let nonce = Nonce::try_assume_unique_for_key(&nonce).map_err(|_| EncryptError::Crypto)?;
    // The padding delimiter of the last record.
    let mut record = [plaintext, &[0x02]].concat();
    key.seal_in_place_append_tag(nonce, Aad::empty(), &mut record)
        .map_err(|_| EncryptError::Crypto)?;

    let mut body = Vec::with_capacity(HEADER_LEN + record.len());
    body.extend_from_slice(salt);
    body.extend_from_slice(&RECORD_SIZE.to_be_bytes());
    body.push(PUBLIC_KEY_LEN as u8);
    body.extend_from_slice(as_public);
    body.extend_from_slice(&record);
    Ok(body)
}

struct Len(usize);

impl KeyType for Len {
    fn len(&self) -> usize {
        self.0
    }
}

fn expand(prk: &hkdf::Prk, info: &[u8], len: usize) -> Result<Vec<u8>, EncryptError> {
    let mut out = vec![0u8; len];
    prk.expand(&[info], Len(len))
        .and_then(|okm| okm.fill(&mut out))
        .map_err(|_| EncryptError::Crypto)?;
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;

    fn b64(value: &str) -> Vec<u8> {
        let value: String = value.split_whitespace().collect();
        URL_SAFE_NO_PAD.decode(value).expect("base64url")
    }

    /// The receiving side, as a browser decrypts a push.
    pub(crate) fn decrypt(body: &[u8], ua_private: &PrivateKey, auth_secret: &[u8]) -> Vec<u8> {
        let (salt, rest) = body.split_at(SALT_LEN);
        let (record_size, rest) = rest.split_at(4);
        assert_eq!(record_size, RECORD_SIZE.to_be_bytes());
        let (id_len, rest) = rest.split_first().expect("key id length");
        let (as_public, ciphertext) = rest.split_at(usize::from(*id_len));
        let ua_public = ua_private.compute_public_key().expect("public key");
        let ikm = agreement::agree(
            ua_private,
            UnparsedPublicKey::new(&ECDH_P256, as_public),
            (),
            |ecdh_secret| {
                let key_info =
                    [b"WebPush: info\0".as_slice(), ua_public.as_ref(), as_public].concat();
                expand(
                    &Salt::new(HKDF_SHA256, auth_secret).extract(ecdh_secret),
                    &key_info,
                    32,
                )
                .map_err(|_| ())
            },
        )
        .expect("agreement");
        let prk = Salt::new(HKDF_SHA256, salt).extract(&ikm);
        let cek = expand(&prk, b"Content-Encoding: aes128gcm\0", 16).expect("cek");
        let nonce = expand(&prk, b"Content-Encoding: nonce\0", 12).expect("nonce");
        let key = LessSafeKey::new(UnboundKey::new(&AES_128_GCM, &cek).expect("key"));
        let mut record = ciphertext.to_vec();
        let plain = key
            .open_in_place(
                Nonce::try_assume_unique_for_key(&nonce).expect("nonce"),
                Aad::empty(),
                &mut record,
            )
            .expect("authentic");
        let delimiter = plain.iter().rposition(|b| *b != 0).expect("delimiter");
        assert_eq!(plain[delimiter], 0x02, "the last record's delimiter");
        plain[..delimiter].to_vec()
    }

    /// RFC 8291 Appendix A, with Section 5's result.
    #[test]
    fn matches_the_rfc_8291_example() {
        let as_private = PrivateKey::from_private_key(
            &ECDH_P256,
            &b64("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw"),
        )
        .expect("as_private");
        let salt: [u8; SALT_LEN] = b64("DGv6ra1nlYgDCS1FRnbzlw").try_into().expect("salt");
        let body = encrypt_with(
            b"When I grow up, I want to be a watermelon",
            &b64("BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcx aOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4"),
            &b64("BTBZMqHH6r4Tts7J_aSIgg"),
            &as_private,
            &salt,
        )
        .expect("encrypt");
        let header = b64(
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27ml
             mlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8",
        );
        let ciphertext = b64(
            "8pfeW0KbunFT06SuDKoJH9Ql87S1QUrdirN6GcG7sFz1y1sqLgVi1VhjVkHsUoEs
             bI_0LpXMuGvnzQ",
        );
        assert_eq!(header.len(), HEADER_LEN);
        assert_eq!(
            URL_SAFE_NO_PAD.encode(&body),
            URL_SAFE_NO_PAD.encode([header, ciphertext].concat())
        );
        let ua_private = PrivateKey::from_private_key(
            &ECDH_P256,
            &b64("q1dXpw3UpT5VOmu_cf_v6ih07Aems3njxI-JWgLcM94"),
        )
        .expect("ua_private");
        assert_eq!(
            decrypt(&body, &ua_private, &b64("BTBZMqHH6r4Tts7J_aSIgg")),
            b"When I grow up, I want to be a watermelon"
        );
    }

    #[test]
    fn a_browser_decrypts_what_it_was_sent() {
        let ua_private = PrivateKey::generate(&ECDH_P256).expect("ua key");
        let ua_public = ua_private.compute_public_key().expect("ua public");
        let auth = [7u8; AUTH_SECRET_LEN];
        let body = encrypt(b"{\"title\":\"Alice\"}", ua_public.as_ref(), &auth).expect("encrypt");
        assert_eq!(decrypt(&body, &ua_private, &auth), b"{\"title\":\"Alice\"}");
    }

    #[test]
    fn every_push_has_its_own_key_and_salt() {
        let ua_private = PrivateKey::generate(&ECDH_P256).expect("ua key");
        let ua_public = ua_private.compute_public_key().expect("ua public");
        let auth = [1u8; AUTH_SECRET_LEN];
        let a = encrypt(b"same", ua_public.as_ref(), &auth).expect("a");
        let b = encrypt(b"same", ua_public.as_ref(), &auth).expect("b");
        assert_ne!(a[..HEADER_LEN], b[..HEADER_LEN]);
    }

    #[test]
    fn the_largest_payload_fills_a_4096_byte_body() {
        let ua_private = PrivateKey::generate(&ECDH_P256).expect("ua key");
        let ua_public = ua_private.compute_public_key().expect("ua public");
        let auth = [2u8; AUTH_SECRET_LEN];
        let body = encrypt(&vec![b'a'; MAX_PLAINTEXT], ua_public.as_ref(), &auth).expect("fits");
        assert_eq!(body.len(), MAX_BODY);
        assert_eq!(
            encrypt(&vec![b'a'; MAX_PLAINTEXT + 1], ua_public.as_ref(), &auth),
            Err(EncryptError::TooLarge(MAX_PLAINTEXT + 1))
        );
    }

    #[test]
    fn a_malformed_subscription_is_refused() {
        let ua_private = PrivateKey::generate(&ECDH_P256).expect("ua key");
        let ua_public = ua_private.compute_public_key().expect("ua public");
        let auth = [3u8; AUTH_SECRET_LEN];
        assert_eq!(
            encrypt(b"x", &ua_public.as_ref()[..33], &auth),
            Err(EncryptError::PublicKey)
        );
        let mut off_curve = ua_public.as_ref().to_vec();
        off_curve[64] ^= 1;
        assert_eq!(
            encrypt(b"x", &off_curve, &auth),
            Err(EncryptError::PublicKey)
        );
        assert_eq!(
            encrypt(b"x", ua_public.as_ref(), &auth[..15]),
            Err(EncryptError::AuthSecret)
        );
    }
}
