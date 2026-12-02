//! SHA-256 as lower-case hex: the one helper of the crate.
//!
//! Pattern: none (pure functions) — shared by the step fingerprint (`By::step_for`) and the `v5` file store.

use sha2::{Digest, Sha256};

/// Lower-case hex SHA-256 of bytes.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex32(&Sha256::digest(bytes).into())
}

/// Lower-case hex of 32 bytes.
#[must_use]
pub fn hex32(b: &[u8; 32]) -> String {
    b.iter()
        .map(|x| format!("{x:02x}"))
        .collect::<Vec<_>>()
        .concat()
}
