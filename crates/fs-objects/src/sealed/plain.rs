//! Reading a file's first bytes and an engine message as a refusal.
//!
//! Pattern: Adapter - turns a file header and an engine message into the refusals of this module (parse, don't validate).

use std::io::Read;
use std::path::Path;

use super::SealedError;
use crate::Error;

/// The first 16 bytes of every plain `SQLite` file.
const PLAIN_HEADER: &[u8; 16] = b"SQLite format 3\0";

/// The file starts like a plain database.
pub(super) fn is_plaintext(path: &Path) -> bool {
    let mut head = [0_u8; 16];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok()
        && &head == PLAIN_HEADER
}

/// Only a failed decryption is the key's fault, and a provider with no key is a missing key; every other engine message
/// (damaged, short, locked) is `Store`, so no screen offers "new key" (= data loss) for a file that merely cannot be read now.
pub(super) fn open_failed(e: &Error) -> SealedError {
    match e {
        Error::Key(_) => SealedError::KeyMissing,
        other
            if other
                .to_string()
                .to_lowercase()
                .contains("decryption failed") =>
        {
            SealedError::WrongKey
        }
        _ => SealedError::Store,
    }
}
