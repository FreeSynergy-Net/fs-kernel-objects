//! The opaque foreign part of an import: what a format package keeps of a file that this system has no field for (unknown vCard
//! properties and the like), under a count cap and a byte cap.
//!
//! Pattern: Value Object + smart constructor (`OpaqueCaps::new` clamps, `OpaqueKeep::collect` is the only way in). The caps are DATA
//! (a deployment may lower them) below a COMPILED ceiling that data can never raise. What does not fit is dropped and only COUNTED
//! (`left_out` is a number, never a name or a value). The kept bytes are never parsed into a field, never searched and never shown (no
//! `Display`, `Debug` shows counts only); the only way to them is `write_back`, which answers only the SAME typed [`FormatName`] that
//! read them in. What this type CANNOT prove is that the caller is that format's package and no AI seat: a name is not a proof. The seat
//! rule (no AI seat ever reaches `write_back`) is the format host's, on its card (PA-5b), not a promise of this value.

use std::fmt;

/// The name of a format package, as the format directory spells it: 1 to 32 characters of `a-z`, `0-9` and `-`, starting with a letter.
/// Typed, so a look-alike text (capitals, spaces, a path) never becomes a format name.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FormatName(String);

/// Why a text is no format name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BadFormatName;

impl fmt::Display for BadFormatName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a format name is 1 to 32 characters of a-z, 0-9 and -, starting with a letter")
    }
}

impl std::error::Error for BadFormatName {}

impl FormatName {
    /// The typed name.
    ///
    /// # Errors
    /// [`BadFormatName`].
    pub fn new(name: &str) -> Result<Self, BadFormatName> {
        let ok = (1..=32).contains(&name.len())
            && name.starts_with(|c: char| c.is_ascii_lowercase())
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        ok.then(|| Self(name.to_owned())).ok_or(BadFormatName)
    }

    /// The name as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The compiled ceiling of kept opaque parts per object; data may lower the cap, never raise it.
pub const MAX_OPAQUE_PARTS: usize = 256;
/// The compiled ceiling of kept opaque bytes per object (all parts together).
pub const MAX_OPAQUE_BYTES: usize = 64 * 1024;

/// The caps in force: a count and a byte total, both clamped to the compiled ceilings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpaqueCaps {
    parts: usize,
    bytes: usize,
}

impl OpaqueCaps {
    /// The caps from data; a value above its ceiling becomes the ceiling.
    #[must_use]
    pub fn new(parts: usize, bytes: usize) -> Self {
        Self {
            parts: parts.min(MAX_OPAQUE_PARTS),
            bytes: bytes.min(MAX_OPAQUE_BYTES),
        }
    }

    /// The count cap in force.
    #[must_use]
    pub fn parts(&self) -> usize {
        self.parts
    }

    /// The byte cap in force.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

impl Default for OpaqueCaps {
    /// The ceilings themselves.
    fn default() -> Self {
        Self::new(MAX_OPAQUE_PARTS, MAX_OPAQUE_BYTES)
    }
}

/// What an import kept as opaque, and how many parts did not fit.
#[derive(Clone, PartialEq, Eq)]
pub struct OpaqueKeep {
    format: FormatName,
    parts: Vec<Vec<u8>>,
    left_out: usize,
}

impl OpaqueKeep {
    /// Keep the parts of `format`, in order, while both caps hold; every part that does not fit (the count is full, the total would pass
    /// the byte cap, or the part alone is above it) is dropped and only counted. Once a part is dropped, later parts are tried
    /// again (a small part may still fit).
    #[must_use]
    pub fn collect<I: IntoIterator<Item = Vec<u8>>>(
        format: &FormatName,
        caps: OpaqueCaps,
        parts: I,
    ) -> Self {
        let mut kept: Vec<Vec<u8>> = Vec::new();
        let mut total = 0_usize;
        let mut left_out = 0_usize;
        for part in parts {
            let fits = kept.len() < caps.parts
                && total
                    .checked_add(part.len())
                    .is_some_and(|sum| sum <= caps.bytes);
            if fits {
                total += part.len();
                kept.push(part);
            } else {
                left_out = left_out.saturating_add(1);
            }
        }
        Self {
            format: format.clone(),
            parts: kept,
            left_out,
        }
    }

    /// How many parts did not fit (a number only).
    #[must_use]
    pub fn left_out(&self) -> usize {
        self.left_out
    }

    /// How many parts are kept.
    #[must_use]
    pub fn kept(&self) -> usize {
        self.parts.len()
    }

    /// The parts for the export of `format`, in the order they were read; `None` for any other format. This is the only way to the
    /// bytes; who may call it is the format host's rule (see the module doc), not something this value can check.
    #[must_use]
    pub fn write_back(&self, format: &FormatName) -> Option<&[Vec<u8>]> {
        (&self.format == format).then_some(self.parts.as_slice())
    }
}

impl fmt::Debug for OpaqueKeep {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "OpaqueKeep({}: {} kept, {} left out, masked)",
            self.format.as_str(),
            self.parts.len(),
            self.left_out
        )
    }
}
