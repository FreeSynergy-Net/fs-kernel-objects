//! [`Provenance`]: where a COPY or a give-away of a lifted block came from.
//!
//! Pattern: Value Object. A copy is a NEW full object with a new id; it never puts back and never shares the id of the block it came
//! from. The provenance is the only link: source container and block, the version that was copied, who copied it and when.

use serde::{Deserialize, Serialize};

use crate::{BlockDigest, Lift, ObjectId, Timestamp};

/// The origin of a copied block.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provenance {
    /// The container the block was copied from.
    pub source_home: ObjectId,
    /// The stable id of the block it was copied from.
    pub source_block: String,
    /// The version of the block that was copied.
    pub version: BlockDigest,
    /// Who copied it.
    pub who: String,
    /// When it was copied.
    pub at: Timestamp,
}

impl Lift {
    /// The provenance of a copy of this lift made now by `who`. The copy is a new object with its own id; this lift is not used
    /// again for it and the copy cannot be put back.
    pub fn provenance(&self, who: impl Into<String>, at: Timestamp) -> Provenance {
        Provenance {
            source_home: self.home(),
            source_block: self.block().to_owned(),
            version: *self.expect(),
            who: who.into(),
            at,
        }
    }
}
