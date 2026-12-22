//! The start lock: one holder per file, for as long as the holder lives.
//!
//! Pattern: Guard (RAII, scoped locking): a file lock (`flock` on Unix, `LockFileEx` on Windows, both through
//! `std::fs::File::try_lock`) released when the guard drops; the waiting is a poll on a plain thread, so it needs no timer of the async
//! runtime and is capped.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::SealedError;

/// How long a start waits for the lock before it answers `busy`.
pub const DEFAULT_WAIT: Duration = Duration::from_secs(30);

const POLL: Duration = Duration::from_millis(20);

/// The held lock of one file. Dropping it frees the file for the next start.
#[derive(Debug)]
pub struct StartLock {
    _file: File,
}

/// The path of the lock file next to the store file (`<path>.lock`). Never delete it while a start holds it. Public so that a program
/// scanning the files next to the store can skip it (on Windows the held lock file is unreadable for others).
#[must_use]
pub fn lock_path(path: &Path) -> PathBuf {
    let mut n = path.as_os_str().to_owned();
    n.push(".lock");
    PathBuf::from(n)
}

fn take(path: &Path, wait: Duration) -> Result<StartLock, SealedError> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock_path(path))
        .map_err(|_| SealedError::Io)?;
    // `None` = the sum overflows (a very long wait): wait without an end instead of panicking.
    let end = Instant::now().checked_add(wait);
    let waiting = || end.is_none_or(|e| Instant::now() < e);
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(StartLock { _file: file }),
            Err(TryLockError::WouldBlock) if waiting() => std::thread::sleep(POLL),
            Err(TryLockError::WouldBlock) => return Err(SealedError::Busy),
            Err(TryLockError::Error(_)) => return Err(SealedError::Io),
        }
    }
}

impl StartLock {
    /// Take the lock of `path`, waiting at most `wait`; the wait runs on its own thread. If the caller is cancelled the lock is dropped
    /// at once, so a cancelled caller never keeps it.
    ///
    /// # Errors
    /// `Busy` after `wait`; `Io` when the lock file cannot be made or locked, or the waiting thread died.
    pub async fn acquire(path: &Path, wait: Duration) -> Result<Self, SealedError> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let path = path.to_owned();
        std::thread::Builder::new()
            .name("sealed-start-lock".into())
            .spawn(move || {
                let _ = tx.send(take(&path, wait));
            })
            .map_err(|_| SealedError::Io)?;
        rx.await.unwrap_or(Err(SealedError::Io))
    }
}
