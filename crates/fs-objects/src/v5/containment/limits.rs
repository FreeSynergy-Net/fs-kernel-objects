//! The limits, the host trait and the small types of the "contained in" writer.
//!
//! Pattern: Value Object (plain data) + Port (the host asks).

use fs_kernel_types::ObjectId;

use super::super::codec::invalid;
use super::super::error::Result;

/// The data limits of the tree. Both may only be LOWERED below a compiled ceiling; a value above it is refused at the start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    depth: usize,
    key_bytes: usize,
}

impl Limits {
    /// The default depth cap (levels from the top, the container itself counted).
    pub const DEFAULT_DEPTH: usize = 32;
    /// The compiled ceiling of the depth cap.
    pub const DEPTH_CEILING: usize = 64;
    /// The default most bytes of an order key.
    pub const DEFAULT_KEY_BYTES: usize = 64;
    /// The compiled ceiling of the key length.
    pub const KEY_BYTES_CEILING: usize = 256;

    /// The limits `depth` and `key_bytes`.
    ///
    /// # Errors
    /// `Invalid` when one is zero or above its compiled ceiling.
    pub fn new(depth: usize, key_bytes: usize) -> Result<Self> {
        if depth == 0 || depth > Self::DEPTH_CEILING {
            return Err(invalid("containment.depth", "above the compiled ceiling"));
        }
        if key_bytes == 0 || key_bytes > Self::KEY_BYTES_CEILING {
            return Err(invalid(
                "containment.key_bytes",
                "above the compiled ceiling",
            ));
        }
        Ok(Self { depth, key_bytes })
    }

    /// The depth cap.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.depth
    }

    /// The most bytes of an order key.
    #[must_use]
    pub fn key_bytes(&self) -> usize {
        self.key_bytes
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            depth: Self::DEFAULT_DEPTH,
            key_bytes: Self::DEFAULT_KEY_BYTES,
        }
    }
}

/// What the store asks the host (which knows the actor, the rights and the declared kinds). The store has none of these.
pub trait Placing {
    /// Whether the actor may write `object`.
    fn may_write(&self, object: ObjectId) -> bool;
    /// Whether the actor may see `object` (a listing leaves out what the actor may not see, without a count).
    fn may_see(&self, object: ObjectId) -> bool;
    /// The kind names a container of the type `container_type` accepts (`Declared::ACCEPTS`); empty = nothing.
    fn accepts(&self, container_type: &str) -> &'static [&'static str];
}

/// Where among the new siblings the object goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    /// Before every sibling.
    First,
    /// After every sibling.
    Last,
    /// Right after this sibling (it must be in the same container).
    After(ObjectId),
}

/// What a move did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    /// The container before (`None`: the object was at the top, or not placed yet).
    pub from: Option<ObjectId>,
    /// The order key now (lower-case hex).
    pub key: String,
}
