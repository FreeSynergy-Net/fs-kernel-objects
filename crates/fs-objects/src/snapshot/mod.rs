//! Snapshots of store files: the ONE copy routine (never overwrites, numbers a taken name, checks the copy), used by
//! the v4 migration and by the migration guard of the store.
//!
//! Pattern: Transaction script (copy, then compare the SHA-256 of both files).

mod copy;
mod error;
pub(crate) mod keep;

pub use copy::{backup_file, fingerprint, unique_sibling};
pub use error::SnapshotError;
