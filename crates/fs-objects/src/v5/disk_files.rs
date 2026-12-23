//! Files on the local disk, one per content.
//!
//! Pattern: Adapter – a further kind of [`FileStore`], over one folder: the name of a file is the SHA-256 of its bytes,
//! and a file appears whole or not at all (temporary file in the same folder, then an atomic rename). A file larger than the most size
//! (default [`DEFAULT_LIMIT`]) is refused on read and on write; `remove` and `clean_parts` take files away.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use fs_kernel_types::{FileRef, MediaType};

use super::checksum::Checksum;
use super::error::{Error, Result};
use super::files::{FileStore, no_such_file};
use super::no_follow::open_no_follow;
use super::private_dir;

/// Files in one folder of the local disk. Needs a tokio runtime (the disk work runs on its blocking threads).
///
/// The folder belongs to this store: on Unix it is set to 0700 and every file is 0600. No link is followed at the
/// folder or at a file; links further up the path are followed. The bytes are not encrypted, and the store does not
/// protect against another program of the same OS user. A write that was cut off may leave a `.part-` file behind.
pub struct DiskFiles {
    root: PathBuf,
    limit: u64,
}

/// The default most bytes of one file (read or write): 256 MiB. A file above it is refused, never read into memory.
pub const DEFAULT_LIMIT: u64 = 256 * 1024 * 1024;

impl DiskFiles {
    /// Opens the folder, making it (with its parents) when it is missing. A relative path is resolved now.
    ///
    /// # Errors
    /// `Unavailable` when the folder cannot be made or taken, or when the path is a link or a file.
    pub fn open(root: &Path) -> Result<Self> {
        // `components` drops a trailing slash, which would make a link look like the folder behind it.
        let root: PathBuf = std::path::absolute(root)
            .map_err(|e| refusal("the folder cannot be used", &e))?
            .components()
            .collect();
        private_dir::make(&root).map_err(|e| refusal("the folder cannot be used", &e))?;
        Ok(Self {
            root,
            limit: DEFAULT_LIMIT,
        })
    }

    /// The same folder with another most size of one file, in bytes.
    #[must_use]
    pub fn with_limit(mut self, bytes: u64) -> Self {
        self.limit = bytes;
        self
    }

    /// Removes the file of this reference. RULE FOR THE CALLER: the name is the SHA-256 of the bytes, so other records may share
    /// the same file; the caller removes it only after it has PROVEN that no other reference holds the same name (the store does not
    /// count references). A name that is not there is no error.
    ///
    /// # Errors
    /// `Unavailable` when the name is not a plain file or cannot be removed.
    pub async fn remove(&self, f: &FileRef) -> Result<()> {
        let path = self.path(Checksum::named_by(&f.iri).ok_or_else(|| no_such_file(f))?);
        match blocking(move || remove_plain(&path)).await? {
            Ok(()) => Ok(()),
            Err(e) => Err(refusal("the file cannot be removed", &e)),
        }
    }

    /// Removes the `.part-` files that a cut-off write left behind and that are older than `age`; answers how many went.
    ///
    /// # Errors
    /// `Unavailable` when the folder cannot be read.
    pub async fn clean_parts(&self, age: std::time::Duration) -> Result<usize> {
        let root = self.root.clone();
        blocking(move || sweep(&root, age))
            .await?
            .map_err(|e| refusal("the folder cannot be cleaned", &e))
    }

    fn path(&self, sum: Checksum) -> PathBuf {
        self.root.join(sum.hex())
    }
}

#[async_trait]
impl FileStore for DiskFiles {
    async fn read(&self, f: &FileRef) -> Result<Vec<u8>> {
        let path = self.path(Checksum::named_by(&f.iri).ok_or_else(|| no_such_file(f))?);
        let limit = self.limit;
        match blocking(move || contents(&path, limit)).await? {
            Ok(bytes) => Checksum::promised(f).admit(bytes),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Err(no_such_file(f)),
            Err(e) => Err(refusal("the file cannot be read", &e)),
        }
    }

    async fn write(&self, bytes: Vec<u8>, media: &MediaType) -> Result<FileRef> {
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > self.limit {
            return Err(Error::Unavailable(
                "the file is larger than the most size of this folder".into(),
            ));
        }
        let sum = Checksum::of(&bytes);
        let file = sum.file_ref(media)?;
        let (root, target) = (self.root.clone(), self.path(sum));
        let limit = self.limit;
        blocking(move || keep(&root, &target, sum, &bytes, limit))
            .await?
            .map_err(|e| refusal("the file cannot be written", &e))?;
        Ok(file)
    }
}

/// A refusal says what went wrong, never where: paths stay out of errors and logs.
fn refusal(what: &str, e: &io::Error) -> Error {
    Error::Unavailable(format!("{what}: {}", e.kind()))
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| Error::Unavailable("the file work stopped".into()))
}

/// The bytes of a plain file.
fn contents(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let file = open_no_follow(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::other("not a plain file"));
    }
    if meta.len() > limit {
        return Err(io::Error::other("larger than the most size"));
    }
    // The size can grow after the check: read one byte more than the limit and refuse if it is there.
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1)).read_to_end(&mut bytes)?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > limit {
        return Err(io::Error::other("larger than the most size"));
    }
    Ok(bytes)
}

/// Removes a plain file (never a link or a folder); a missing name is fine.
fn remove_plain(path: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(m) if m.is_file() => std::fs::remove_file(path),
        Ok(_) => Err(io::Error::other("not a plain file")),
    }
}

/// Removes the `.part-` files older than `age` in `root` (plain files only).
fn sweep(root: &Path, age: std::time::Duration) -> io::Result<usize> {
    let mut gone = 0;
    for entry in std::fs::read_dir(root)? {
        let entry = entry?;
        if !entry.file_name().to_string_lossy().starts_with(".part-") {
            continue;
        }
        let meta = entry.metadata()?;
        let old = meta
            .modified()
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|e| e >= age);
        if meta.is_file() && old {
            std::fs::remove_file(entry.path())?;
            gone += 1;
        }
    }
    Ok(gone)
}

/// Whether `target` is a plain file with exactly these bytes.
fn holds(target: &Path, sum: Checksum, limit: u64) -> bool {
    contents(target, limit).is_ok_and(|bytes| sum.fits(&bytes))
}

/// Puts the bytes at `target`, unless they are there. A damaged file or a link at that name is replaced, not followed.
fn keep(root: &Path, target: &Path, sum: Checksum, bytes: &[u8], limit: u64) -> io::Result<()> {
    if !holds(target, sum, limit) {
        // A new name of its own for every writer, mode 0600 on Unix; removed again if anything fails.
        let mut part = tempfile::Builder::new()
            .prefix(".part-")
            .tempfile_in(root)?;
        part.write_all(bytes)?;
        part.as_file().sync_all()?;
        if let Err(e) = part.persist(target) {
            // Windows may refuse to replace a file that is open; then another writer of these bytes was first.
            if !holds(target, sum, limit) {
                return Err(e.error);
            }
        }
    }
    private_dir::sync(root)
}
