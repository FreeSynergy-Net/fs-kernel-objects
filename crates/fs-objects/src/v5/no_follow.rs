//! Opening a file without following a link at its last part.
//!
//! Pattern: Adapter – one signature over the open flag of each system; the caller then asks the OPEN file what it is.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;

/// Opens `path` to read. Unix: a link is an error (`O_NOFOLLOW`), and a pipe under that name does not block the open
/// (`O_NONBLOCK`; no effect on a plain file).
#[cfg(unix)]
pub(super) fn open_no_follow(path: &Path) -> io::Result<File> {
    use rustix::fs::OFlags;
    use std::os::unix::fs::OpenOptionsExt;

    let flags = (OFlags::NOFOLLOW | OFlags::NONBLOCK).bits();
    OpenOptions::new()
        .read(true)
        .custom_flags(i32::try_from(flags).map_err(io::Error::other)?)
        .open(path)
}

/// Opens `path` to read. Windows: a link is opened itself (`FILE_FLAG_OPEN_REPARSE_POINT`), so the open file says it is
/// no plain file.
#[cfg(windows)]
pub(super) fn open_no_follow(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;

    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
}
