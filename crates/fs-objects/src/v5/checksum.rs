//! The name of a file by its content.
//!
//! Pattern: Value Object – the SHA-256 of a file's bytes, and the one place that knows its `urn:sha256:<hex>` name.

use fs_kernel_types::{BasicValue, FileRef, MediaType, Reference};
use sha2::{Digest, Sha256};

use super::codec::invalid;
use super::error::{Error, Result};
use super::original::{hex32, original_iri};

const PREFIX: &str = "urn:sha256:";

/// The SHA-256 of a file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Checksum([u8; 32]);

impl Checksum {
    /// The checksum of these bytes.
    pub(super) fn of(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }

    /// The checksum a reference names; `None` for every other spelling (so a name can never be a path).
    pub(super) fn named_by(iri: &Reference) -> Option<Self> {
        let canonical = iri.canonical();
        let hex = canonical.strip_prefix(PREFIX)?.as_bytes();
        if hex.len() != 64 {
            return None;
        }
        let nibble = |c: u8| match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            _ => None,
        };
        let mut sha = [0_u8; 32];
        for (b, pair) in sha.iter_mut().zip(hex.as_chunks::<2>().0) {
            *b = nibble(pair[0])? * 16 + nibble(pair[1])?;
        }
        Some(Self(sha))
    }

    /// Whether the checksum of the bytes is this one.
    pub(super) fn fits(self, bytes: &[u8]) -> bool {
        Self::of(bytes) == self
    }

    /// 64 lower-case hex digits.
    pub(super) fn hex(self) -> String {
        hex32(&self.0)
    }

    /// The reference to a file with this checksum.
    pub(super) fn file_ref(self, media: &MediaType) -> Result<FileRef> {
        let iri = Reference::parse(&original_iri(&self.hex()))
            .map_err(|_| Error::Unavailable("no reference for a checksum".into()))?;
        Ok(FileRef {
            iri,
            sha256: self.0,
            media_type: media.clone(),
        })
    }

    /// The checksum a reference promises.
    pub(super) fn promised(f: &FileRef) -> Self {
        Self(f.sha256)
    }

    /// The bytes, if this is their checksum.
    pub(super) fn admit(self, bytes: Vec<u8>) -> Result<Vec<u8>> {
        if self.fits(&bytes) {
            Ok(bytes)
        } else {
            Err(invalid(
                "source",
                "the checksum of the file differs from its reference",
            ))
        }
    }
}
