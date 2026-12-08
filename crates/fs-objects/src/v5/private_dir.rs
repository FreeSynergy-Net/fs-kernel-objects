//! A folder of one's own, and making its entries durable.
//!
//! Pattern: Adapter – one signature over the folder calls of each system.

use std::fs;
use std::io;
use std::path::Path;

/// Makes `dir` (and missing parents) and takes it as one's own: it must be a folder itself, not a link to one. Unix:
/// the mode becomes 0700. Windows: the access list is inherited from the parent.
pub(super) fn make(dir: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)?;
    if !fs::symlink_metadata(dir)?.is_dir() {
        return Err(io::Error::from(io::ErrorKind::NotADirectory));
    }
    #[cfg(unix)]
    fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    Ok(())
}

/// Writes the entries of `dir` to the disk, so a rename into it survives a power cut.
#[cfg(unix)]
pub(super) fn sync(dir: &Path) -> io::Result<()> {
    fs::File::open(dir)?.sync_all()
}

/// Windows has no such call for a folder; the file itself was written to the disk before the rename.
#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps)]
pub(super) fn sync(_dir: &Path) -> io::Result<()> {
    Ok(())
}
