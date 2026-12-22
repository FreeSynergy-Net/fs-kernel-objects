//! Where received and written files live (fs-files at the border): a small trait and a memory implementation.
//!
//! Pattern: Adapter port. A `FileRef` carries the checksum, so a read can be checked against what was promised.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use async_trait::async_trait;
use fs_kernel_types::{BasicValue, FileRef, MediaType};

use super::checksum::Checksum;
use super::error::{Error, Result};

/// Read and write files by reference.
#[async_trait]
pub trait FileStore: Send + Sync {
    /// The bytes of a file.
    async fn read(&self, f: &FileRef) -> Result<Vec<u8>>;
    /// Keep bytes; the reference carries their checksum.
    async fn write(&self, bytes: Vec<u8>, media: &MediaType) -> Result<FileRef>;
}

/// The refusal of every store for a reference it has no file for.
pub(super) fn no_such_file(f: &FileRef) -> Error {
    Error::Unavailable(format!("no such file {}", f.iri.canonical()))
}

/// Files in memory (tests, and programs before fs-files is wired in).
#[derive(Default)]
pub struct MemoryFiles(Mutex<HashMap<String, Vec<u8>>>);

impl MemoryFiles {
    /// Put bytes in and get the reference (`urn:sha256:<hex>`).
    ///
    /// # Errors
    /// `Unavailable` when the reference cannot be built (never in practice: it is made from hex).
    pub fn put(&self, bytes: &[u8], media: &MediaType) -> Result<FileRef> {
        let file = Checksum::of(bytes).file_ref(media)?;
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(file.iri.canonical(), bytes.to_vec());
        Ok(file)
    }
}

#[async_trait]
impl FileStore for MemoryFiles {
    async fn read(&self, f: &FileRef) -> Result<Vec<u8>> {
        let bytes = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&f.iri.canonical())
            .cloned();
        Checksum::promised(f).admit(bytes.ok_or_else(|| no_such_file(f))?)
    }

    async fn write(&self, bytes: Vec<u8>, media: &MediaType) -> Result<FileRef> {
        self.put(&bytes, media)
    }
}
