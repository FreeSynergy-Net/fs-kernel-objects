//! Error type shared by all backends.
//!
//! Pattern: none (plain `thiserror` enum) — one error type so backends are interchangeable.

use crate::ObjectId;

/// Result alias for store operations.
pub type Result<T> = std::result::Result<T, Error>;

/// Errors returned by a [`Store`](crate::Store).
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The object does not exist.
    #[error("object {0} not found")]
    NotFound(ObjectId),
    /// The input violates a store rule (empty `name`, bad activity kind, ...).
    #[error("invalid input: {0}")]
    Invalid(String),
    /// Undo/redo cannot be applied because the object changed in the meantime.
    #[error("conflict: {0}")]
    Conflict(String),
    /// ADR 0030: an original, once stored, is never rewritten.
    #[error("the original of object {0} is immutable")]
    OriginalImmutable(ObjectId),
    /// ADR 0029: sensitive objects need an encrypted store.
    #[error("object {0} is marked sensitive but the store is not encrypted")]
    EncryptionRequired(ObjectId),
    /// Key provider failed or the key is unusable.
    #[error("encryption key error: {0}")]
    Key(String),
    /// (De)serialisation of stored JSON failed.
    #[error("serialisation error: {0}")]
    Serde(#[from] serde_json::Error),
    /// The store is sealed (closed until it is opened with its key): it tells nothing about its content.
    #[error("the store is sealed")]
    Sealed,
    /// The database backend failed.
    #[error("backend error: {0}")]
    Backend(String),
    /// The file needs migration steps (from schema `from` to `to`), and nobody agreed to exactly that: nothing was changed.
    #[error(
        "the file is at schema version {from} and needs migration to {to}: consent to exactly that plan is needed (nothing was changed)"
    )]
    MigrationNeedsConsent {
        /// The version the file has.
        from: i64,
        /// The version this fs-objects needs.
        to: i64,
    },
    /// The snapshot before a one-way migration could not be made or did not verify: nothing was migrated.
    #[error("no snapshot, so no migration (nothing was changed): {0}")]
    SnapshotFailed(String),
}

impl From<turso::Error> for Error {
    fn from(e: turso::Error) -> Self {
        Error::Backend(e.to_string())
    }
}

impl From<fs_object_model::ModelError> for Error {
    fn from(e: fs_object_model::ModelError) -> Self {
        match e {
            fs_object_model::ModelError::Invalid(why) => Error::Invalid(why),
            // `ModelError` is `#[non_exhaustive]`: a later kind of refusal is still an invalid input here.
            other => Error::Invalid(other.to_string()),
        }
    }
}
