//! Lift and put back: work on a LIFTED working copy of one block, then put it back with the version that was read (`expect`).
//!
//! Pattern: Value Object + pure decision (no store here). The host re-reads the block of the home in the same transaction as the
//! write and passes its CURRENT digest; this module decides what may happen and says why not. Nothing is stored per block, the lift
//! record lives in the session of the person who lifted, and an abandoned lift leaves nothing behind.
//!
//! The rules: the put-back must come from the actor that lifted; it needs a write right on the HOME container; a block that changed
//! in between is a [`PutBackError::Conflict`] (the person sees both and merges, never a silent overwrite); an AI seat never writes
//! directly, its put-back becomes an [`Annotation`](crate::Annotation) that a human accepts later with the same `expect`.

use std::fmt;

use crate::{Annotation, BlockDigest, ObjectId};

/// Who is acting: a person, or an AI seat (a bot, a run, a job). The door decides this, never the caller's word about itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Acting {
    /// A person.
    Person,
    /// An AI seat, a bot, a run or a job.
    Ai,
}

/// One lifted block: where it came from and the version that was read. Held by the session of `actor`; it is not a second truth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lift {
    home: ObjectId,
    block: String,
    expect: BlockDigest,
    actor: String,
}

impl Lift {
    /// The lift of `block` in the container `home`, read at version `expect`, by `actor` (the canonical text of the actor's id).
    pub fn new(
        home: ObjectId,
        block: impl Into<String>,
        expect: BlockDigest,
        actor: impl Into<String>,
    ) -> Self {
        Self {
            home,
            block: block.into(),
            expect,
            actor: actor.into(),
        }
    }

    /// The container the block lives in.
    pub fn home(&self) -> ObjectId {
        self.home
    }

    /// The stable id of the block.
    pub fn block(&self) -> &str {
        &self.block
    }

    /// The version that was read.
    pub fn expect(&self) -> &BlockDigest {
        &self.expect
    }

    /// The actor that lifted.
    pub fn actor(&self) -> &str {
        &self.actor
    }

    /// What may happen when `actor` (acting as `acting`) puts `body` back. `current` is the digest of the block in the home NOW,
    /// read in the same transaction as the write; `may_write_home` is the host's answer for the write right on the home container.
    ///
    /// # Errors
    /// See [`PutBackError`]; every refusal changes nothing.
    pub fn put_back(
        &self,
        actor: &str,
        acting: Acting,
        may_write_home: bool,
        current: &BlockDigest,
        body: impl Into<String>,
    ) -> Result<PutBack, PutBackError> {
        // one answer for a stranger's record and for a missing right: nothing says which of the two it was
        if actor != self.actor || !may_write_home {
            return Err(PutBackError::NotAllowed);
        }
        if *current != self.expect {
            return Err(PutBackError::Conflict {
                expected: self.expect,
                current: *current,
            });
        }
        let body = body.into();
        Ok(match acting {
            Acting::Person => PutBack::Apply { body },
            Acting::Ai => PutBack::Propose(Annotation::editing(
                self.home,
                self.block.clone(),
                self.expect,
                body,
                actor.to_owned(),
            )),
        })
    }
}

/// What a put-back leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PutBack {
    /// Write `body` into the block (a person put it back and nothing changed in between).
    Apply {
        /// The new canonical content of the block.
        body: String,
    },
    /// An AI seat put it back: nothing is written, the proposal waits for a human accept.
    Propose(Annotation),
}

/// Why a put-back is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PutBackError {
    /// Another actor than the one that lifted, or no write right on the home: one answer for both.
    NotAllowed,
    /// The block changed since it was lifted. Nothing was written; the person sees both versions and merges.
    Conflict {
        /// The version that was lifted.
        expected: BlockDigest,
        /// The version in the home now.
        current: BlockDigest,
    },
}

impl fmt::Display for PutBackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAllowed => f.write_str("not allowed"),
            Self::Conflict { .. } => f.write_str("the block changed since it was lifted"),
        }
    }
}

impl std::error::Error for PutBackError {}
