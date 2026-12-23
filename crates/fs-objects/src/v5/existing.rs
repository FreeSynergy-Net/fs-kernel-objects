//! OV5-8: open a store that must already exist, and set aside a file this program cannot use.
//!
//! Pattern: Facade over `Store::inspect` (look first, change nothing) + Command (`set_aside`: move the file and its companions away,
//! never delete). User rule 07.12.: no data migration; an old-layout or unreadable file is not read, it is moved aside and a fresh store
//! starts. Deviation: none.

use std::path::{Path, PathBuf};

use super::error::Result;
use super::inspect::Inspect;
use super::registry::Domain;
use super::store::Store;

/// The words added to the file name of a store that was set aside (a number follows if the name is taken).
const ASIDE: &str = "set-aside";
/// The files the engine keeps next to the main file.
const COMPANIONS: [&str; 3] = ["-wal", "-shm", "-log"];

/// What `Store::open_existing` found.
#[non_exhaustive]
pub enum Existing {
    /// The file is a store this program may use, and it is open.
    Open(Store),
    /// There is no file: nothing was created.
    Absent,
    /// There is a file, but it is not usable (newer, damaged, foreign): nothing was changed; the caller may `set_aside` it.
    Unusable(Inspect),
}

impl std::fmt::Debug for Existing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Open(_) => f.write_str("Open(..)"),
            Self::Absent => f.write_str("Absent"),
            Self::Unusable(i) => f.debug_tuple("Unusable").field(i).finish(),
        }
    }
}

impl Store {
    /// Opens the store at `path` ONLY if it already exists and fits `domain`; it never creates a file.
    ///
    /// # Errors
    /// The engine's error when a file that looked usable cannot be opened.
    pub async fn open_existing(path: &str, domain: &Domain, now: i64) -> Result<Existing> {
        match Self::inspect(path, domain).await? {
            Inspect::Absent => Ok(Existing::Absent),
            Inspect::Fits { .. } => Self::open(path, now).await.map(Existing::Open),
            other => Ok(Existing::Unusable(other)),
        }
    }
}

fn named(base: &Path, n: u32) -> PathBuf {
    let mut name = base.as_os_str().to_owned();
    name.push(format!(".{ASIDE}"));
    if n > 1 {
        name.push(format!(".{n}"));
    }
    PathBuf::from(name)
}

fn taken(base: &Path, n: u32) -> bool {
    let target = named(base, n);
    std::fs::symlink_metadata(&target).is_ok()
        || COMPANIONS.iter().any(|c| {
            let mut p = target.as_os_str().to_owned();
            p.push(c);
            std::fs::symlink_metadata(PathBuf::from(p)).is_ok()
        })
}

/// Moves the file at `path` and its companions (`-wal`, `-shm`, `-log`) aside, renamed to `<name>.set-aside` (`.2`, `.3` ... if the
/// name is taken); nothing is deleted. Answers the new name of the main file so the caller can tell the person, or `None` when there was
/// nothing to move.
///
/// The companions go first and the main file last: a start that dies between the two steps still finds the main file and sets it aside
/// again; it never finds a missing main file next to an old log that a fresh store could replay. Companions without a main file are a
/// leftover of such a death and are set aside too.
///
/// # Errors
/// A rename fails (the main file is then still where it was; the caller must not start a store on it).
pub fn set_aside(path: &Path) -> std::io::Result<Option<PathBuf>> {
    let mut n = 1;
    while taken(path, n) {
        n += 1;
    }
    let target = named(path, n);
    let mut moved = false;
    for companion in COMPANIONS {
        let (mut from, mut to) = (path.as_os_str().to_owned(), target.as_os_str().to_owned());
        from.push(companion);
        to.push(companion);
        let from = PathBuf::from(from);
        if std::fs::symlink_metadata(&from).is_ok() {
            std::fs::rename(&from, PathBuf::from(to))?;
            moved = true;
        }
    }
    if std::fs::symlink_metadata(path).is_ok() {
        std::fs::rename(path, &target)?;
        moved = true;
    }
    Ok(moved.then_some(target))
}
