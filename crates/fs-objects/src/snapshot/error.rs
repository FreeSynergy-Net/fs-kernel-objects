//! The error of a snapshot: a plain value, mapped by each caller into its own layer's error.
//!
//! Pattern: none (plain `thiserror` enum).

/// What went wrong taking, checking or restoring a copy of a store file.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SnapshotError {
    /// A file operation failed (`what: reason`).
    #[error("{0}")]
    Io(String),
    /// The copy differs from the original (checksum).
    #[error("the copy differs from the original")]
    Differs,
}

/// A snapshot result.
pub type Result<T> = std::result::Result<T, SnapshotError>;
