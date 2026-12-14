//! Files on the local disk, one per content.
//!
//! Pattern: Adapter – a further kind of [`FileStore`], over one folder: the name of a file is the SHA-256 of its bytes,
//! and a file appears whole or not at all (temporary file in the same folder, then an atomic rename).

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
}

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
        Ok(Self { root })
    }

    fn path(&self, sum: Checksum) -> PathBuf {
        self.root.join(sum.hex())
    }
}

#[async_trait]
impl FileStore for DiskFiles {
    async fn read(&self, f: &FileRef) -> Result<Vec<u8>> {
        let path = self.path(Checksum::named_by(&f.iri).ok_or_else(|| no_such_file(f))?);
        match blocking(move || contents(&path)).await? {
            Ok(bytes) => Checksum::promised(f).admit(bytes),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Err(no_such_file(f)),
            Err(e) => Err(refusal("the file cannot be read", &e)),
        }
    }

    async fn write(&self, bytes: Vec<u8>, media: &MediaType) -> Result<FileRef> {
        let sum = Checksum::of(&bytes);
        let file = sum.file_ref(media)?;
        let (root, target) = (self.root.clone(), self.path(sum));
        blocking(move || keep(&root, &target, sum, &bytes))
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
fn contents(path: &Path) -> io::Result<Vec<u8>> {
    let mut file = open_no_follow(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("not a plain file"));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Whether `target` is a plain file with exactly these bytes.
fn holds(target: &Path, sum: Checksum) -> bool {
    contents(target).is_ok_and(|bytes| sum.fits(&bytes))
}

/// Puts the bytes at `target`, unless they are there. A damaged file or a link at that name is replaced, not followed.
fn keep(root: &Path, target: &Path, sum: Checksum, bytes: &[u8]) -> io::Result<()> {
    if !holds(target, sum) {
        // A new name of its own for every writer, mode 0600 on Unix; removed again if anything fails.
        let mut part = tempfile::Builder::new()
            .prefix(".part-")
            .tempfile_in(root)?;
        part.write_all(bytes)?;
        part.as_file().sync_all()?;
        if let Err(e) = part.persist(target) {
            // Windows may refuse to replace a file that is open; then another writer of these bytes was first.
            if !holds(target, sum) {
                return Err(e.error);
            }
        }
    }
    private_dir::sync(root)
}
