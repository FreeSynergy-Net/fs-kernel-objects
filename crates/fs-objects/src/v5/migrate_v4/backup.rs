//! The v4 backup: the shared snapshot copy (`crate::snapshot`), with its error mapped into this layer's.
//!
//! Pattern: Adapter (the snapshot error as the layer's `Unavailable`).

use std::path::{Path, PathBuf};

use crate::snapshot;
use crate::v5::error::{Error, Result};

fn map(e: &snapshot::SnapshotError) -> Error {
    Error::Unavailable(e.to_string())
}

/// `<path><suffix>`, or `<path><suffix>.1`, `.2`, ... for the first name that does not exist yet.
#[must_use]
pub fn unique_sibling(path: &Path, suffix: &str) -> PathBuf {
    snapshot::unique_sibling(path, suffix)
}

/// SHA-256 (hex) over the file and its `-wal` file, see [`snapshot::fingerprint`].
///
/// # Errors
/// `Unavailable` when a file cannot be read.
pub fn fingerprint(path: &Path) -> Result<String> {
    snapshot::fingerprint(path).map_err(|e| map(&e))
}

/// Copy the v4 file (and its `-wal` file) to `<file>.v4.bak` and verify it.
///
/// # Errors
/// `Unavailable` when the file cannot be read, the copy cannot be created, or the copy differs.
pub fn backup_file(v4: &Path) -> Result<PathBuf> {
    snapshot::backup_file(v4).map_err(|e| map(&e))
}
