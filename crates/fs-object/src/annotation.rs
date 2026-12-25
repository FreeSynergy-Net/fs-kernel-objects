//! [`Annotation`]: a note on one block that is not the block itself, shaped as a W3C Web Annotation; defined ONCE for proposals now and
//! for comments later (`motivation`).
//!
//! Pattern: Value Object with sealed ways in. The target is (home container, block id, the version it was made against). Its sight
//! and its AI ceiling are the HOME's, never its own. The creator is NEVER taken from a payload or from the reader: it is set in
//! exactly three ways, each by the door: [`Annotation::propose`] (the creator is the seat's actor), [`Annotation::from_store`]
//! (the store's own stored column, behind a [`StoreProof`]) and [`Annotation::import`] (an import or a sync re-stamps with the
//! importing seat; a foreign creator that came with the payload is kept only as untrusted text). An annotation is not `Clone` and
//! has no `Deserialize`; `accept` consumes it, so it can be accepted once. A person accepts it; the accept runs the same check as a
//! put-back, with the version the annotation was made against.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{Acting, ActorId, BlockDigest, ObjectId, PutBack, PutBackError, Seat, StoreProof};

/// Why the annotation was made. Closed for now: only editing; commenting and the others come later in the same kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Motivation {
    /// A proposed change of the block's content.
    Editing,
}

/// What the annotation is about: one block of one container, as it was when the annotation was made.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Target {
    home: ObjectId,
    block: String,
    expect: BlockDigest,
}

impl Target {
    /// The container the block lives in.
    pub fn home(&self) -> ObjectId {
        self.home
    }

    /// The stable id of the block.
    pub fn block(&self) -> &str {
        &self.block
    }

    /// The version of the block the annotation was made against.
    pub fn expect(&self) -> &BlockDigest {
        &self.expect
    }
}

/// The parts of an annotation that come from outside (a payload, an import): everything but the creator, which only the door sets.
/// `claimed_creator` is what the payload says about its maker: it is kept as untrusted text and never becomes the creator.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnotationParts {
    /// The container the block lives in.
    pub home: ObjectId,
    /// The stable id of the block.
    pub block: String,
    /// The version the annotation was made against.
    pub expect: BlockDigest,
    /// The proposed content.
    pub body: String,
    /// Why it was made.
    pub motivation: Motivation,
    /// What the payload claims about its maker (untrusted text).
    #[serde(default)]
    pub claimed_creator: Option<String>,
}

/// A stored annotation as the store keeps it: the parts and the creator column that only the door wrote.
#[derive(Debug, PartialEq, Eq)]
pub struct StoredAnnotation {
    /// The parts.
    pub parts: AnnotationParts,
    /// The creator column of the store.
    pub creator: ActorId,
    /// The run the creator acted in.
    pub run: Option<String>,
}

/// A note on one block, made by an actor (and the run it ran in, if any).
#[derive(PartialEq, Eq, Serialize)]
pub struct Annotation {
    target: Target,
    body: String,
    creator: ActorId,
    run: Option<String>,
    motivation: Motivation,
    untrusted_creator: Option<String>,
}

impl fmt::Debug for Annotation {
    /// The body is the content of a block: never shown.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Annotation")
            .field("target", &self.target)
            .field("creator", &self.creator)
            .field("motivation", &self.motivation)
            .finish_non_exhaustive()
    }
}

impl Annotation {
    /// A proposed change `body` of `block` made against `expect`, by the actor of `seat`, for the home of `seat`.
    ///
    /// # Errors
    /// `NotAllowed` when the door found no write right on the home.
    pub fn propose(
        seat: &Seat,
        block: String,
        expect: BlockDigest,
        body: String,
    ) -> Result<Self, PutBackError> {
        if !seat.may_write() {
            return Err(PutBackError::NotAllowed);
        }
        Ok(Self {
            target: Target {
                home: seat.home(),
                block,
                expect,
            },
            body,
            creator: seat.actor(),
            run: seat.run().map(str::to_owned),
            motivation: Motivation::Editing,
            untrusted_creator: None,
        })
    }

    /// An annotation that comes from outside (import, sync): the creator is the importing seat, never the payload's claim. The seat
    /// must be for the home the payload names and must have a write right there: the same rule as `propose` and `put_back`.
    ///
    /// # Errors
    /// `NotAllowed` (one answer, no hint) when the seat is for another home or has no write right on it.
    pub fn import(parts: AnnotationParts, seat: &Seat) -> Result<Self, PutBackError> {
        if parts.home != seat.home() || !seat.may_write() {
            return Err(PutBackError::NotAllowed);
        }
        Ok(Self {
            target: Target {
                home: parts.home,
                block: parts.block,
                expect: parts.expect,
            },
            body: parts.body,
            creator: seat.actor(),
            run: seat.run().map(str::to_owned),
            motivation: parts.motivation,
            untrusted_creator: parts.claimed_creator,
        })
    }

    /// Read back from the store's own row: the stored creator column is trusted, because only the door writes it at create.
    pub fn from_store(row: StoredAnnotation, _proof: StoreProof) -> Self {
        Self {
            target: Target {
                home: row.parts.home,
                block: row.parts.block,
                expect: row.parts.expect,
            },
            body: row.parts.body,
            creator: row.creator,
            run: row.run,
            motivation: row.parts.motivation,
            untrusted_creator: row.parts.claimed_creator,
        }
    }

    /// What the annotation is about.
    pub fn target(&self) -> &Target {
        &self.target
    }

    /// The proposed content.
    pub fn body(&self) -> &str {
        &self.body
    }

    /// Who made it, as the door stamped it.
    pub fn creator(&self) -> ActorId {
        self.creator
    }

    /// The run the creator acted in.
    pub fn run(&self) -> Option<&str> {
        self.run.as_deref()
    }

    /// What an imported payload claimed about its maker. Untrusted text, shown as such, never a creator.
    pub fn untrusted_creator(&self) -> Option<&str> {
        self.untrusted_creator.as_deref()
    }

    /// Why it was made.
    pub fn motivation(&self) -> Motivation {
        self.motivation
    }

    /// A person accepts the proposal: the same put-back, with the annotation's `expect`. `seat` is the accepting person, for the home
    /// of the annotation; `current` the digest of the block in the home now. Consumes the annotation: it is accepted once.
    ///
    /// # Errors
    /// `NotAllowed` when the seat is not a person, is for another home or has no write right; `Conflict` when the block changed.
    #[must_use = "the accepted content must be written"]
    pub fn accept(self, seat: &Seat, current: &BlockDigest) -> Result<PutBack, PutBackError> {
        if seat.acting() != Acting::Person || seat.home() != self.target.home || !seat.may_write() {
            return Err(PutBackError::NotAllowed);
        }
        if *current != self.target.expect {
            return Err(PutBackError::Conflict {
                expected: self.target.expect,
                current: *current,
            });
        }
        Ok(PutBack::Apply { body: self.body })
    }
}
