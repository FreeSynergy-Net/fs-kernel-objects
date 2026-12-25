//! Lift and put back: work on a LIFTED working copy of one block, then put it back with the version that was read (`expect`).
//!
//! Pattern: Value Object + pure decision (no store here). The host re-reads the block of the home in the same transaction as the
//! write and passes its CURRENT digest (read from the target home only: the digest binds the block id, not the container); this
//! module decides what may happen and says why not. Nothing is stored per block, the lift record lives in the session of the actor
//! who lifted, and an abandoned lift leaves nothing behind.
//!
//! The rules: the put-back must come from the actor that lifted, for the same home, with a write right on that home (all three facts
//! come from the door in a [`Seat`]); a block that changed in between is a [`PutBackError::Conflict`] (the person sees both and
//! merges, never a silent overwrite); an AI seat never writes directly, its put-back becomes an [`Annotation`] that a person
//! accepts later with the same `expect`.

use std::fmt;

use crate::{Acting, Annotation, BlockDigest, ObjectId, Seat};

/// One lifted block: where it came from and the version that was read. Held by the session of `actor`; it is not a second truth.
#[derive(Debug, PartialEq, Eq)]
pub struct Lift {
    home: ObjectId,
    block: String,
    expect: BlockDigest,
    actor: crate::ActorId,
}

impl Lift {
    /// The lift of `block` in the home of `seat`, read at version `expect`, by the actor of `seat`.
    pub fn new(seat: &Seat, block: impl Into<String>, expect: BlockDigest) -> Self {
        Self {
            home: seat.home(),
            block: block.into(),
            expect,
            actor: seat.actor(),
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
    pub fn actor(&self) -> crate::ActorId {
        self.actor
    }

    /// What may happen when `seat` puts `body` back. `current` is the digest of the block in the home NOW, read in the same
    /// transaction as the write.
    ///
    /// # Errors
    /// See [`PutBackError`]; every refusal changes nothing.
    pub fn put_back(
        &self,
        seat: &Seat,
        current: &BlockDigest,
        body: impl Into<String>,
    ) -> Result<PutBack, PutBackError> {
        // one answer, no hint, for another actor, another home and a missing right; it comes before the content comparison
        if seat.actor() != self.actor || seat.home() != self.home || !seat.may_write() {
            return Err(PutBackError::NotAllowed);
        }
        if *current != self.expect {
            return Err(PutBackError::Conflict {
                expected: self.expect,
                current: *current,
            });
        }
        let body = body.into();
        Ok(match seat.acting() {
            Acting::Person => PutBack::Apply { body },
            _ => PutBack::Propose(Annotation::propose(
                seat,
                self.block.clone(),
                self.expect,
                body,
            )?),
        })
    }
}

/// What a put-back leads to.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
#[must_use]
pub enum PutBack {
    /// Write `body` into the block (a person put it back and nothing changed in between).
    Apply {
        /// The new canonical content of the block.
        body: String,
    },
    /// An AI seat put it back: nothing is written, the proposal waits for a person to accept it.
    Propose(Annotation),
}

/// Why a put-back is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PutBackError {
    /// Another actor than the one that lifted, another home, or no write right on the home: one answer for all, no hint.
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
