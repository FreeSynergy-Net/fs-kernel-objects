//! Identifiers: [`ObjectId`] (re-export of the one id of `fs-types`) and [`ActivityId`] (`UUIDv7`, ADR 0027).
//! A refused [`ActivityId`] is a [`ModelError`](crate::ModelError), a refused [`ObjectId`] a `fs_types::TypeProblem`.
//!
//! Pattern: Newtype — distinct id types so an object id can never be passed where an activity id
//! is expected.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ModelError, Result};

/// Identifier of an object: `UUIDv7` (RFC 9562, ADR 0027). No `Default`: an id is made with `new` or read.
pub use fs_types::ObjectId;

/// Identifier of an activity-log entry: `UUIDv7`, so id order is log order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ActivityId(Uuid);

impl ActivityId {
    /// Parse from a UUID; only version 7 is accepted (ADR 0027).
    pub fn from_uuid(u: Uuid) -> Result<Self> {
        if u.get_version_num() == 7 {
            Ok(Self(u))
        } else {
            Err(ModelError::Invalid(format!("{u} is not a UUIDv7")))
        }
    }

    /// The underlying UUID.
    pub fn as_uuid(&self) -> Uuid {
        self.0
    }

    /// A fresh id. Callers that need strict monotonicity within a process
    /// (the backends do) use [`ActivityId::next_after`].
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    /// A fresh id that is strictly greater than `last`.
    pub fn next_after(last: Option<ActivityId>) -> Self {
        let fresh = Uuid::now_v7();
        match last {
            Some(l) if fresh <= l.0 => {
                // Same millisecond (or clock step back): increment the random tail.
                Self(Uuid::from_u128(l.0.as_u128() + 1))
            }
            _ => Self(fresh),
        }
    }
}
impl Default for ActivityId {
    fn default() -> Self {
        Self::new()
    }
}
impl fmt::Display for ActivityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.hyphenated().fmt(f)
    }
}
impl FromStr for ActivityId {
    type Err = ModelError;
    fn from_str(s: &str) -> Result<Self> {
        let s = s.strip_prefix("urn:uuid:").unwrap_or(s);
        let u = Uuid::parse_str(s).map_err(|e| ModelError::Invalid(e.to_string()))?;
        Self::from_uuid(u)
    }
}
