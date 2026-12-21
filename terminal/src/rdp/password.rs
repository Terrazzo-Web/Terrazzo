//! Reversible obfuscation keyed by the local server's stored login hash.
use aes_gcm::Aes256Gcm;
use aes_gcm::Nonce;
use aes_gcm::aead::Aead;
use aes_gcm::aead::KeyInit;
use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use sha2::Digest;
use sha2::Sha256;

use super::OBFUSCATED_PREFIX;

pub(super) fn no_store(
    mut response: terrazzo::axum::response::Response,
) -> terrazzo::axum::response::Response {
    response.headers_mut().insert(
        terrazzo::http::header::CACHE_CONTROL,
        terrazzo::http::HeaderValue::from_static("no-store"),
    );
    response
}

pub(crate) fn server_hash() -> Option<Vec<u8>> {
    let server = crate::backend::client_service::remote_fn_service::remote_fn_server().ok()?;
    let config = server.config().server.get();
    Some(config.auth.password.as_ref()?.hash.clone())
}

/// Already-prefixed values are opaque, including values encrypted with an old key.
pub(crate) fn obfuscate(password: &str, hash: Option<&[u8]>) -> String {
    if password.is_empty() || password.starts_with(OBFUSCATED_PREFIX) {
        return password.to_owned();
    }
    let Some(hash) = hash else {
        return String::new();
    };
    let mut nonce = [0; 12];
    if getrandom::fill(&mut nonce).is_err() {
        return String::new();
    }
    let cipher = Aes256Gcm::new(&Sha256::digest(hash));
    let Ok(ciphertext) = cipher.encrypt(&Nonce::from(nonce), password.as_bytes()) else {
        return String::new();
    };
    let mut payload = nonce.to_vec();
    payload.extend(ciphertext);
    format!("{OBFUSCATED_PREFIX}{}", BASE64_STANDARD.encode(payload))
}

/// Invalid ciphertext, missing keys and changed login hashes silently resolve to empty.
pub(crate) fn cleartext(password: &str, hash: Option<&[u8]>) -> String {
    fn decrypt(password: &str, hash: Option<&[u8]>) -> Option<String> {
        let payload = BASE64_STANDARD
            .decode(password.strip_prefix(OBFUSCATED_PREFIX)?)
            .ok()?;
        let (nonce, ciphertext) = payload.split_at_checked(12)?;
        let nonce: [u8; 12] = nonce.try_into().ok()?;
        let cipher = Aes256Gcm::new(&Sha256::digest(hash?));
        let plaintext = cipher.decrypt(&Nonce::from(nonce), ciphertext).ok()?;
        String::from_utf8(plaintext).ok()
    }
    decrypt(password, hash).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_resave() {
        let hash = Some(b"stored login hash".as_slice());
        for password in ["secret", "pässword🔑"] {
            let saved = obfuscate(password, hash);
            assert!(saved.starts_with(OBFUSCATED_PREFIX));
            assert!(!saved.contains(password));
            assert_eq!(cleartext(&saved, hash), password);
            assert_eq!(obfuscate(&saved, hash), saved);
            assert_ne!(obfuscate(password, hash), saved);
        }
        assert_eq!(obfuscate("", hash), "");
    }

    #[test]
    fn invalid_passwords_resolve_to_empty() {
        let hash = Some(b"stored login hash".as_slice());
        let saved = obfuscate("secret", hash);
        assert_eq!(cleartext(&saved, Some(b"changed hash")), "");
        assert_eq!(cleartext(&saved, None), "");
        assert_eq!(obfuscate(&saved, Some(b"changed hash")), saved);
        assert_eq!(obfuscate(&saved, None), saved);
        assert_eq!(obfuscate("secret", None), "");
        for invalid in [
            "",
            "plaintext",
            "OBFUSCATED:",
            "OBFUSCATED:invalid",
            "OBFUSCATED:AAAA",
        ] {
            assert_eq!(cleartext(invalid, hash), "");
        }
        let mut payload = BASE64_STANDARD
            .decode(saved.strip_prefix(OBFUSCATED_PREFIX).unwrap())
            .unwrap();
        *payload.last_mut().unwrap() ^= 1;
        assert_eq!(
            cleartext(
                &format!("{OBFUSCATED_PREFIX}{}", BASE64_STANDARD.encode(payload)),
                hash
            ),
            ""
        );
        assert_eq!(obfuscate("OBFUSCATED:invalid", hash), "OBFUSCATED:invalid");
    }
}
