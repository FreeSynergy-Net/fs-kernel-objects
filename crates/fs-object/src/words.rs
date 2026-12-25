//! The record words: [`Word`], why a word is refused ([`Refused`], [`WordError`]) and what a word wants written ([`WritePlan`]).
//!
//! Pattern: none (plain data) — the words themselves are inherent methods of [`crate::Object`]; this module only names them.

use std::fmt;

use crate::{ObjectId, Revision};

/// A record word: the one set of ways to change an object, written once for every kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Word {
    /// Make a new object.
    Create,
    /// Change the value of a live object.
    Change,
    /// Mark an object deleted (it can come back).
    Delete,
    /// Bring a deleted object back.
    Restore,
    /// Remove a deleted object for good.
    Purge,
}

/// Why a record word was refused for the state the object is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Refused {
    /// The object is deleted; only restore and purge apply.
    Deleted,
    /// The object is live; restore and purge apply to a deleted object only.
    NotDeleted,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Deleted => f.write_str("the object is deleted"),
            Self::NotDeleted => f.write_str("the object is not deleted"),
        }
    }
}

impl std::error::Error for Refused {}

/// Why a record word on an object failed: the state refuses it, or the new value fails the check.
#[derive(Debug)]
#[non_exhaustive]
pub enum WordError<P> {
    /// The state of the object refuses the word.
    State(Refused),
    /// The new value is no value of the kind.
    Problem(P),
}

impl<P: fmt::Display> fmt::Display for WordError<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::State(why) => write!(f, "{why}"),
            Self::Problem(why) => write!(f, "{why}"),
        }
    }
}

impl<P: fmt::Debug + fmt::Display> std::error::Error for WordError<P> {}

/// What a record word wants written: nothing is written by the word itself.
///
/// The store takes a plan only together with the proof of the guard step (a later step of the contract).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WritePlan {
    word: Word,
    target: ObjectId,
    revision: Revision,
    text: Option<String>,
}

impl WritePlan {
    pub(crate) fn new(
        word: Word,
        target: ObjectId,
        revision: Revision,
        text: Option<String>,
    ) -> Self {
        Self {
            word,
            target,
            revision,
            text,
        }
    }

    /// The record word.
    pub fn word(&self) -> Word {
        self.word
    }
    /// The object the plan is about.
    pub fn target(&self) -> ObjectId {
        self.target
    }
    /// The revision the object has after the plan is written.
    pub fn revision(&self) -> Revision {
        self.revision
    }
    /// The canonical text to store (`Create`, `Change`, `Restore`); `None` for `Delete` and `Purge`.
    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }
}
