//! The file copy of a snapshot (once moved out of the v4 migration): never overwrites, numbers a name that is taken, checks the copy.
//!
//! Pattern: Transaction script (copy, then compare the SHA-256 of both files). Files are read in blocks, never whole.

use std::fmt::Write as _;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::keep::reader;

use super::error::{Result, SnapshotError as Error};

fn io(what: &str, e: &std::io::Error) -> Error {
    Error::Io(format!("{what}: {e}"))
}

/// `<path><suffix>`, or `<path><suffix>.1`, `.2`, ... for the first name that does not exist yet.
#[must_use]
pub fn unique_sibling(path: &Path, suffix: &str) -> PathBuf {
    let base = format!("{}{suffix}", path.display());
    let mut cand = PathBuf::from(&base);
    let mut n = 0_u32;
    while cand.exists() {
        n += 1;
        cand = PathBuf::from(format!("{base}.{n}"));
    }
    cand
}

/// The size of one block read from a file: the memory a checksum needs, however large the file is.
pub(super) const BLOCK: usize = 64 * 1024;

/// Feed a reader into a hash in blocks of at most [`BLOCK`] bytes.
pub(super) fn feed(r: &mut impl Read, h: &mut Sha256) -> std::io::Result<()> {
    let mut buf = vec![0_u8; BLOCK];
    loop {
        match r.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => h.update(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

/// `keep`: read through the never-closed descriptor (store files), see `keep.rs`.
fn feed_file(path: &Path, h: &mut Sha256, what: &str, keep: bool) -> Result<()> {
    let mut f = reader(path, keep).map_err(|e| io(what, &e))?;
    feed(&mut f, h).map_err(|e| io(what, &e))
}

fn sha(path: &Path, keep: bool) -> Result<Vec<u8>> {
    let mut h = Sha256::new();
    feed_file(path, &mut h, "read for the checksum", keep)?;
    Ok(h.finalize().to_vec())
}

/// The copy must have the same SHA-256 as the original (`keep`: the original is a store file).
fn verify_copy_of(from: &Path, to: &Path, keep: bool) -> Result<()> {
    if sha(from, keep)? == sha(to, false)? {
        Ok(())
    } else {
        Err(Error::Differs)
    }
}

/// Copy to a NEW file. A copy that fails after it was created is removed again (it is this run's own file).
fn copy_new(from: &Path, to: &Path, keep: bool) -> Result<()> {
    let mut src = reader(from, keep).map_err(|e| io("read the v4 file", &e))?;
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    // A copy of a store holds the person's data: owner-only from the first byte (never wider than the store itself).
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
    let mut f = opts
        .open(to)
        .map_err(|e| io("create the backup (never overwrites)", &e))?;
    let done = std::io::copy(&mut src, &mut f)
        .map(|_| ())
        .and_then(|()| f.sync_all())
        .map_err(|e| io("write the backup", &e))
        .and_then(|()| verify_copy_of(from, to, keep));
    if done.is_err() {
        let _ = fs::remove_file(to);
    }
    done
}

/// The copy must have the same SHA-256 as the original (an ordinary read; the unit tests use it).
#[cfg(test)]
pub(super) fn verify_copy(from: &Path, to: &Path) -> Result<()> {
    verify_copy_of(from, to, false)
}

/// SHA-256 (hex) over the file and, when there is one, its `-wal` file: what a person or a program changed in a
/// store file shows here, also while the change still sits in the `-wal` file.
///
/// # Errors
/// `Unavailable` when a file cannot be read.
pub fn fingerprint(path: &Path) -> Result<String> {
    let mut h = Sha256::new();
    feed_file(path, &mut h, "read for the fingerprint", true)?;
    let wal = PathBuf::from(format!("{}-wal", path.display()));
    if wal.is_file() {
        h.update(b"\0wal\0");
        feed_file(
            &wal,
            &mut h,
            "read the -wal file for the fingerprint",
            false,
        )?;
    }
    Ok(h.finalize().iter().fold(String::new(), |mut a, b| {
        let _ = write!(a, "{b:02x}");
        a
    }))
}

/// Copy `store` (and its `-wal` file when there is one and `with_wal`) to `<store><suffix>` (numbered when taken) and verify it.
///
/// # Errors
/// `Io` when the file cannot be read, the copy cannot be created, or `Differs` when the copy differs.
pub fn snapshot_file(store: &Path, suffix: &str, with_wal: bool) -> Result<PathBuf> {
    let to = unique_sibling(store, suffix);
    copy_new(store, &to, true)?;
    let wal = PathBuf::from(format!("{}-wal", store.display()));
    if with_wal
        && wal.exists()
        && let Err(e) = copy_new(&wal, &PathBuf::from(format!("{}-wal", to.display())), false)
    {
        let _ = fs::remove_file(&to);
        return Err(e);
    }
    Ok(to)
}

/// Copy the v4 file (and its `-wal` file when there is one) to `<file>.v4.bak` (numbered when taken) and verify it.
///
/// # Errors
/// As [`snapshot_file`].
pub fn backup_file(v4: &Path) -> Result<PathBuf> {
    snapshot_file(v4, ".v4.bak", true)
}

/// Put a snapshot back as the store file: the snapshot is copied beside the store, verified, the store's `-wal` is removed, and the
/// copy takes the store's name in one rename. The snapshot itself stays (nothing is deleted by a restore). The store must not be open.
///
/// # Errors
/// `Io` / `Differs`: the store file is then as it was (the copy beside it is removed).
pub fn restore_file(snapshot: &Path, store: &Path) -> Result<()> {
    let tmp = unique_sibling(store, ".restore.tmp");
    copy_new(snapshot, &tmp, false)?;
    let wal = PathBuf::from(format!("{}-wal", store.display()));
    if wal.exists() {
        fs::remove_file(&wal).map_err(|e| io("remove the -wal file of the store", &e))?;
    }
    fs::rename(&tmp, store).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        io("put the snapshot in place", &e)
    })
}

/// The bytes a program may still write into the folder of `path`, as the system says (fs4, the same on every platform); `None` when
/// the system gives no answer: the caller then treats the room as UNKNOWN and refuses (fail closed, see [`room_for`]).
#[must_use]
pub fn free_bytes(path: &Path) -> Option<u64> {
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs4::available_space(dir).ok()
}

/// Whether `need` bytes fit in `free`; room that is not known is no room.
///
/// # Errors
/// `Io` with the reason: the room is unknown, or too small.
pub fn room_for(free: Option<u64>, need: u64) -> Result<()> {
    match free {
        None => Err(Error::Io(
            "the free room beside the store is unknown, so no snapshot is taken".into(),
        )),
        Some(free) if free < need => Err(Error::Io(format!(
            "not enough room beside the store: {free} bytes free, {need} needed (file plus margin)"
        ))),
        Some(_) => Ok(()),
    }
}

#[cfg(test)]
#[path = "copy_tests.rs"]
mod tests;
