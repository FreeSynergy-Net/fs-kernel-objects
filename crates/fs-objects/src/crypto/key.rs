//! Cipher and the raw store key.
//!
//! Pattern: Value Object with resource hygiene (RAII wipe) — the key bytes live in an
//! `fs_kernel_types::Secret` (wiped on drop); the type has no `Clone`, no `Display`, no `Serialize`,
//! and `Debug` prints a placeholder. The one read access is [`EncryptionKey::expose`].

use crate::{Error, Result};
use fs_kernel_types::Secret;

/// Ciphers supported by Turso's page encryption.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Cipher {
    /// AES-128-GCM (16-byte key).
    Aes128Gcm,
    /// AES-256-GCM (32-byte key).
    Aes256Gcm,
    /// AEGIS-256 (32-byte key).
    Aegis256,
    /// AEGIS-128L (16-byte key).
    Aegis128L,
}

impl Cipher {
    /// Required key length in bytes.
    pub fn key_len(&self) -> usize {
        match self {
            Cipher::Aes128Gcm | Cipher::Aegis128L => 16,
            Cipher::Aes256Gcm | Cipher::Aegis256 => 32,
        }
    }
    pub(crate) fn turso_name(self) -> &'static str {
        match self {
            Cipher::Aes128Gcm => "aes128gcm",
            Cipher::Aes256Gcm => "aes256gcm",
            Cipher::Aegis256 => "aegis256",
            Cipher::Aegis128L => "aegis128l",
        }
    }
}

/// A raw key for one store. Cannot be cloned (a copy is a second place to wipe and to leak):
///
/// ```compile_fail
/// use fs_objects::{Cipher, EncryptionKey};
/// let k = EncryptionKey::new(Cipher::Aes128Gcm, vec![0; 16]).unwrap();
/// let _copy = k.clone();
/// ```
///
/// Nor shown with `{}`:
///
/// ```compile_fail
/// use fs_objects::{Cipher, EncryptionKey};
/// let k = EncryptionKey::new(Cipher::Aes128Gcm, vec![0; 16]).unwrap();
/// let _t = format!("{k}");
/// ```
pub struct EncryptionKey {
    cipher: Cipher,
    key: Secret<Vec<u8>>,
}

impl std::fmt::Debug for EncryptionKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EncryptionKey")
            .field("cipher", &self.cipher)
            .field("key", &"<redacted>")
            .finish()
    }
}

impl EncryptionKey {
    /// Take the key bytes (moved in; wiped when the key is dropped, also when the length is wrong).
    ///
    /// # Errors
    /// `Error::Key` if the length does not match [`Cipher::key_len`]; the message names cipher and
    /// lengths, never key content.
    pub fn new(cipher: Cipher, bytes: Vec<u8>) -> Result<Self> {
        let key = Secret::new(bytes);
        let got = key.expose_secret().len();
        if got != cipher.key_len() {
            return Err(Error::Key(format!(
                "{cipher:?} needs a {}-byte key, got {got}",
                cipher.key_len()
            )));
        }
        Ok(Self { cipher, key })
    }

    /// The cipher the key is for.
    pub fn cipher(&self) -> Cipher {
        self.cipher
    }

    /// The raw bytes. The one read access: use it only to hand the key to the cipher; do not copy it
    /// into a buffer that outlives the call.
    #[must_use]
    pub fn expose(&self) -> &[u8] {
        self.key.expose_secret()
    }

    /// Lower-case hex of the key (the form Turso wants); the returned text is wiped on drop and is
    /// built in one allocation, so no unwiped intermediate copy is left behind.
    pub(crate) fn hex(&self) -> Secret<String> {
        use std::fmt::Write as _;
        let bytes = self.expose();
        let mut s = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            let _ = write!(s, "{b:02x}");
        }
        Secret::new(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> EncryptionKey {
        EncryptionKey::new(Cipher::Aes256Gcm, (0xA0..0xC0).collect()).unwrap()
    }

    #[test]
    fn debug_shows_neither_bytes_nor_hex() {
        let k = key();
        let all = format!("{k:?} {k:#?} {:?}", Some(&k));
        assert!(all.contains("redacted"));
        for needle in ["160", "a0a1", "A0A1", "[160", "a1, "] {
            assert!(!all.to_lowercase().contains(needle), "{needle} in {all}");
        }
        assert!(!all.contains(&*k.hex().expose_secret().clone()));
    }

    #[test]
    fn wrong_length_is_a_key_error_without_content() {
        let bytes = vec![0xB7; 5];
        let Err(Error::Key(msg)) = EncryptionKey::new(Cipher::Aes256Gcm, bytes) else {
            panic!("expected Error::Key");
        };
        // the cipher name carries a 5 too ("Aes256Gcm"): the length is what ends the sentence
        assert!(msg.contains("32-byte") && msg.ends_with("got 5"), "{msg}");
        assert!(
            !msg.to_lowercase().contains("b7") && !msg.contains("183"),
            "{msg}"
        );
    }

    #[test]
    fn hex_is_lowercase_full_length() {
        let k = EncryptionKey::new(Cipher::Aes128Gcm, vec![0x0f; 16]).unwrap();
        assert_eq!(k.hex().expose_secret(), &"0f".repeat(16));
    }
}
