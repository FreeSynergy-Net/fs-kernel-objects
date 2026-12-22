//! Why a sealed store did not open: one stable word per generic refusal, no text of the engine.
//!
//! Pattern: Value Object - a closed set of refusals, each with one stable word (`code`); nothing of the engine's text reaches the caller.

/// Why the file did not open. Never offer "a new key" for [`SealedError::WrongKey`] or [`SealedError::Store`]: that would be data loss.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SealedError {
    /// The file exists but the key provider has no key: refused, never a new key over an existing file.
    KeyMissing,
    /// The engine reported a failed decryption: the key is wrong OR the encrypted pages are damaged (they cannot be told apart).
    WrongKey,
    /// The file is a plain (unencrypted) database: refused, never worked on silently.
    PlaintextFile,
    /// Another start or a running holder keeps the file's start lock and did not let go within the wait.
    Busy,
    /// The file is not there and the caller did not allow a new one ([`super::Create::Never`]).
    Missing,
    /// The file's existence could not be told, or the lock file could not be made (I/O).
    Io,
    /// The engine or the file said no for another reason than the key (damaged, locked, short, schema).
    Store,
}

impl SealedError {
    /// The stable word of the refusal (what crosses a border).
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::KeyMissing => "key-missing",
            Self::WrongKey => "wrong-key",
            Self::PlaintextFile => "plaintext-file",
            Self::Busy => "busy",
            Self::Missing => "missing",
            Self::Io => "io",
            Self::Store => "store",
        }
    }

    /// Every code, in one place.
    pub const CODES: [&'static str; 7] = [
        "key-missing",
        "wrong-key",
        "plaintext-file",
        "busy",
        "missing",
        "io",
        "store",
    ];
}

impl std::fmt::Display for SealedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for SealedError {}
