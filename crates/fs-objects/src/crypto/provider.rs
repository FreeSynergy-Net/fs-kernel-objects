//! The key strategy and its fixed implementation.
//!
//! Pattern: Strategy — [`KeyProvider`] is the strategy for obtaining a key (static, vault, ...).

use super::EncryptionKey;
use crate::Result;

/// Source of the store key (ADR 0024: key vault, later).
pub trait KeyProvider: Send + Sync {
    /// Key for the store identified by `store_name` (typically the program name / file stem).
    fn key_for(&self, store_name: &str) -> Result<EncryptionKey>;
}

/// A fixed key; for tests and for callers that obtained the key elsewhere.
///
/// Holds the key (wiped on drop); every call builds a fresh [`EncryptionKey`] with its own wiped buffer.
#[derive(Debug)]
pub struct StaticKeyProvider(EncryptionKey);

impl StaticKeyProvider {
    /// Take over `key` (moved, not cloned).
    pub fn new(key: EncryptionKey) -> Self {
        Self(key)
    }
}

impl KeyProvider for StaticKeyProvider {
    fn key_for(&self, _store_name: &str) -> Result<EncryptionKey> {
        EncryptionKey::new(self.0.cipher(), self.0.expose().to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cipher;

    #[test]
    fn static_provider_hands_out_equal_but_independent_keys() {
        let p = StaticKeyProvider::new(
            EncryptionKey::new(Cipher::Aegis256, (1u8..=32).collect()).unwrap(),
        );
        let (a, b) = (p.key_for("x").unwrap(), p.key_for("y").unwrap());
        assert_eq!(a.expose(), b.expose());
        assert_eq!(a.expose(), (1u8..=32).collect::<Vec<_>>().as_slice());
        assert_ne!(a.expose().as_ptr(), b.expose().as_ptr());
        let shown = format!("{p:?}");
        assert!(shown.contains("redacted"), "{shown}");
        assert!(!shown.contains("[1,"), "{shown}");
    }
}
