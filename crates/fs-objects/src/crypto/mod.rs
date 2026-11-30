//! Encryption-at-rest hook (ADR 0024).
//!
//! Pattern: Strategy — [`KeyProvider`] is the strategy for obtaining a key (static, vault, ...);
//! [`EncryptionKey`] is a Value Object with resource hygiene (RAII wipe, see `key`).
//!
//! The store never manages keys itself. A [`KeyProvider`] hands it a key when
//! the store is opened; the future key vault implements this trait.
//! The `TursoStore` maps the key onto Turso's experimental page-level
//! encryption (the whole file and WAL are encrypted).

mod key;
mod provider;

pub use key::{Cipher, EncryptionKey};
pub use provider::{KeyProvider, StaticKeyProvider};
