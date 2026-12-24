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

/// What `Store::open_existing_encrypted` found.
#[non_exhaustive]
pub enum ExistingEncrypted {
    /// The file is an encrypted store of this program that the key opens, and it is open.
    Open(Store),
    /// There is no file: nothing was created. (A caller that still holds a key entry for this store must NOT start a fresh one: a
    /// lost file is not a first start.)
    Absent,
    /// The file is a PLAIN SQLite file (an old store from before the encryption): it is not read, not opened and never encrypted in
    /// place; the caller sets it aside (`set_aside`) and tells the person.
    Plain,
    /// The file is not plain and the key does not open it: a wrong or a missing key (or a damaged first page; the answer cannot tell
    /// them apart). Nothing was changed: the caller refuses to start and never sets the file aside on this answer alone.
    NotDecryptable,
    /// The key opens the file, but it is not usable for this program (newer, damaged inside, foreign): nothing was changed.
    Unusable(Inspect),
}

impl std::fmt::Debug for ExistingEncrypted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Open(_) => f.write_str("Open(..)"),
            Self::Absent => f.write_str("Absent"),
            Self::Plain => f.write_str("Plain"),
            Self::NotDecryptable => f.write_str("NotDecryptable"),
            Self::Unusable(i) => f.debug_tuple("Unusable").field(i).finish(),
        }
    }
}

impl Store {
    /// Opens the ENCRYPTED store at `path` ONLY if it already exists, is encrypted and fits `domain`; it never creates a file and never
    /// encrypts a plain one. The key comes only through `keys` (`store_name` names it), never as a bare value.
    ///
    /// # Errors
    /// The key provider cannot give a key, or the engine's error when a file that looked usable cannot be opened.
    pub async fn open_existing_encrypted(
        path: &str,
        domain: &Domain,
        now: i64,
        keys: &dyn crate::KeyProvider,
        store_name: &str,
    ) -> Result<ExistingEncrypted> {
        let file = Path::new(path);
        // the key first: a key that is refused (no key, a 128-bit cipher) is refused whatever the file is
        crate::turso::encryption::apply(turso::Builder::new_local(path), keys, store_name)
            .map_err(|e| super::error::Error::Unavailable(e.to_string()))?;
        match super::inspect::regular_file(file) {
            Some(Inspect::Absent) => return Ok(ExistingEncrypted::Absent),
            Some(other) => return Ok(ExistingEncrypted::Unusable(other)),
            None => {}
        }
        if super::inspect::header_ok(file) {
            return Ok(ExistingEncrypted::Plain);
        }
        // one identity of a REGULAR file, taken after the look (A4-K3): a link put in between has none, and on Unix none is refused
        let before = super::inspect::identity(file);
        if cfg!(unix) && before.is_none() {
            return Ok(ExistingEncrypted::Unusable(Inspect::Broken {
                cause: "not-regular",
            }));
        }
        match Self::inspect_encrypted(path, domain, keys, store_name).await? {
            Inspect::Fits { .. } => {
                Self::open_encrypted_same(path, now, keys, store_name, before).await
            }
            Inspect::Broken { cause: "open" } => Ok(ExistingEncrypted::NotDecryptable),
            other => Ok(ExistingEncrypted::Unusable(other)),
        }
    }
}

impl Store {
    /// Opens the encrypted store and then checks that the path still names the file `before` looked at (card A4-K1). The engine has no
    /// "must exist" flag: a file removed between the look and the open makes it create a fresh one, and a file swapped makes it open the
    /// other. Either way the identity differs afterwards: the store is dropped and the answer is `Unusable(Broken { cause: "changed" })`.
    /// A fresh file the engine created in that window is left as it is (this code never deletes a file it cannot prove is its own):
    /// the caller refuses to start on `Unusable` and does not set a file aside on this cause.
    async fn open_encrypted_same(
        path: &str,
        now: i64,
        keys: &dyn crate::KeyProvider,
        store_name: &str,
        before: Option<(u64, u64)>,
    ) -> Result<ExistingEncrypted> {
        let store = Self::open_encrypted(path, now, keys, store_name).await?;
        if super::inspect::identity(Path::new(path)) != before {
            drop(store);
            return Ok(ExistingEncrypted::Unusable(Inspect::Broken {
                cause: "changed",
            }));
        }
        Ok(ExistingEncrypted::Open(store))
    }

    /// Test door of the identity rule (A4-K1; only with the `testing` feature, A4-K5): opens as `open_existing_encrypted` does, but with an identity that was taken earlier.
    #[cfg(feature = "testing")]
    #[doc(hidden)]
    pub async fn open_encrypted_after_identity_for_tests(
        path: &str,
        now: i64,
        keys: &dyn crate::KeyProvider,
        store_name: &str,
        before: Option<(u64, u64)>,
    ) -> Result<ExistingEncrypted> {
        Self::open_encrypted_same(path, now, keys, store_name, before).await
    }

    /// The identity (device, inode) of the file at `path` for the test door above.
    #[cfg(feature = "testing")]
    #[doc(hidden)]
    #[must_use]
    pub fn file_identity_for_tests(path: &str) -> Option<(u64, u64)> {
        super::inspect::identity(Path::new(path))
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

/// Moves `from` to `to` and NEVER replaces `to`: a hard link fails when the name exists (atomic), then the old name goes. Where the file
/// system has no hard links, the check-then-rename is the fallback.
fn move_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    match std::fs::hard_link(from, to) {
        Ok(()) => std::fs::remove_file(from),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(e),
        Err(_) if std::fs::symlink_metadata(to).is_ok() => {
            Err(std::io::ErrorKind::AlreadyExists.into())
        }
        Err(_) => std::fs::rename(from, to),
    }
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
/// A move fails, also `AlreadyExists` when the target name appeared in the meantime (nothing is overwritten; the main file is then still
/// where it was and the caller must not start a store on it).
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
            move_no_replace(&from, &PathBuf::from(to))?;
            moved = true;
        }
    }
    if std::fs::symlink_metadata(path).is_ok() {
        move_no_replace(path, &target)?;
        moved = true;
    }
    Ok(moved.then_some(target))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_never_replaces_a_name_that_exists_and_keeps_both_files() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::write(&from, b"from").unwrap();
        std::fs::write(&to, b"taken").unwrap();
        let e = move_no_replace(&from, &to).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&from).unwrap(), b"from");
        assert_eq!(std::fs::read(&to).unwrap(), b"taken");
        let free = dir.path().join("c");
        move_no_replace(&from, &free).unwrap();
        assert!(!from.exists());
        assert_eq!(std::fs::read(&free).unwrap(), b"from");
    }
}
