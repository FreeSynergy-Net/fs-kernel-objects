//! [`Revision`]: the number of the state of an object; it starts at 1 and rises by one with every written change.
//!
//! Pattern: Newtype — a plain counter with a private field, so a revision is made only by the contract
//! ([`Revision::first`], [`Revision::next`]) or read back from storage ([`Revision::from_number`]).

use serde::{Deserialize, Serialize};

/// The revision of an object (1 for the first state).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u64", into = "u64")]
pub struct Revision(u64);

impl Revision {
    /// The first revision.
    pub fn first() -> Self {
        Self(1)
    }
    /// The revision after this one.
    #[must_use]
    pub fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
    /// A revision read back from storage; 0 is no revision.
    pub fn from_number(number: u64) -> Option<Self> {
        (number > 0).then_some(Self(number))
    }
    /// The number.
    pub fn number(self) -> u64 {
        self.0
    }
}

impl TryFrom<u64> for Revision {
    type Error = String;
    fn try_from(number: u64) -> Result<Self, Self::Error> {
        Self::from_number(number).ok_or_else(|| "a revision starts at 1".to_owned())
    }
}

impl From<Revision> for u64 {
    fn from(revision: Revision) -> Self {
        revision.0
    }
}
