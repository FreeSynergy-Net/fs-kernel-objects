//! The version of one block of a document: [`BlockDigest`], a SHA-256 over a fixed encoding of the block's id, kind, attributes and text.
//!
//! Pattern: Value Object + pure function. A put-back carries the digest it read (`expect`); if the block changed meanwhile the digest
//! differs and the put-back is a conflict, never a silent overwrite. Nothing is stored per block: the digest is computed from the
//! block when it is read.
//!
//! Two properties are meant, not bugs: the encoding covers the block's ATTRIBUTES as well as its text (an attribute change in
//! between must not put back silently), and a block that changes A -> B -> A has the same digest at the end (the content is equal).
//! The id and the kind are in the encoding, so two different blocks with equal text never compare equal. The encoding is the
//! contract of the format packages: the CANONICAL text and attribute values are theirs, this function hashes exactly what it is given.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The domain tag: the digest of a block can never equal a SHA-256 made for another purpose.
const TAG: &[u8] = b"fs-object/block-digest/v1\0";

/// The digest of a block (32 bytes; the text form is 64 lower-case hex digits).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockDigest([u8; 32]);

impl BlockDigest {
    /// The bytes of the digest.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Display for BlockDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for BlockDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BlockDigest({self})")
    }
}

/// Why a text is no digest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadDigest;

impl fmt::Display for BadDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a block digest is 64 lower-case hex digits")
    }
}

impl std::error::Error for BadDigest {}

impl FromStr for BlockDigest {
    type Err = BadDigest;
    fn from_str(text: &str) -> Result<Self, BadDigest> {
        let raw = text.as_bytes();
        if raw.len() != 64 {
            return Err(BadDigest);
        }
        let mut out = [0u8; 32];
        for (slot, pair) in out.iter_mut().zip(raw.chunks(2)) {
            let hi = nibble(pair[0]).ok_or(BadDigest)?;
            let lo = nibble(pair[1]).ok_or(BadDigest)?;
            *slot = (hi << 4) | lo;
        }
        Ok(Self(out))
    }
}

fn nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

impl Serialize for BlockDigest {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for BlockDigest {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// What a block is, as the digest sees it. The format package fills it with the CANONICAL strings of its own format.
#[derive(Clone, Copy, Debug)]
pub struct BlockParts<'a> {
    /// The stable block id, as its canonical text.
    pub id: &'a str,
    /// The name of the block kind.
    pub kind: &'a str,
    /// The attributes: (name, canonical text of the value), in any order; the function sorts them by name.
    pub attributes: &'a [(&'a str, &'a str)],
    /// The canonical text of the block.
    pub text: &'a str,
}

/// Why the parts have no digest.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum BlockDigestError {
    /// The id or the kind is empty.
    Empty,
    /// Two attributes have the same name (the digest would depend on the order the caller listed them in).
    DuplicateAttribute(String),
}

impl fmt::Display for BlockDigestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("a block has an id and a kind"),
            Self::DuplicateAttribute(name) => write!(f, "the attribute {name} is listed twice"),
        }
    }
}

impl std::error::Error for BlockDigestError {}

fn field(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

/// The digest of a block. The encoding (version 1): the tag `fs-object/block-digest/v1` and a 0 byte; then `id`, `kind` and `text`,
/// each as a little-endian u64 length and the bytes; then the number of attributes as a u64; then every attribute sorted by name
/// as the length-prefixed name and the length-prefixed value.
pub fn block_digest(parts: &BlockParts<'_>) -> Result<BlockDigest, BlockDigestError> {
    if parts.id.is_empty() || parts.kind.is_empty() {
        return Err(BlockDigestError::Empty);
    }
    let mut attributes: Vec<&(&str, &str)> = parts.attributes.iter().collect();
    attributes.sort_by(|a, b| a.0.cmp(b.0));
    if let Some(pair) = attributes.windows(2).find(|w| w[0].0 == w[1].0) {
        return Err(BlockDigestError::DuplicateAttribute(pair[0].0.to_owned()));
    }
    let mut hasher = Sha256::new();
    hasher.update(TAG);
    field(&mut hasher, parts.id.as_bytes());
    field(&mut hasher, parts.kind.as_bytes());
    field(&mut hasher, parts.text.as_bytes());
    hasher.update((attributes.len() as u64).to_le_bytes());
    for (name, value) in attributes {
        field(&mut hasher, name.as_bytes());
        field(&mut hasher, value.as_bytes());
    }
    Ok(BlockDigest(hasher.finalize().into()))
}
