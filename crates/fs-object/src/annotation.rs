//! [`Annotation`]: a note on one block that is not the block itself, shaped as a W3C Web Annotation; defined ONCE for proposals now and
//! for comments later (`motivation`).
//!
//! Pattern: Value Object. The target is (home container, block id, the version it was made against). Its sight and its AI ceiling are
//! the HOME's, never its own. An editing annotation made by an AI seat is applied only by a human accept, which runs the put-back
//! again with the annotation's `expect`: a block that changed since is a conflict again.

use serde::{Deserialize, Serialize};

use crate::{Acting, BlockDigest, Lift, ObjectId, PutBack, PutBackError};

/// Why the annotation was made. Closed for now: only editing; commenting and the others come later in the same kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Motivation {
    /// A proposed change of the block's content.
    Editing,
}

/// What the annotation is about: one block of one container, as it was when the annotation was made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    /// The container the block lives in.
    pub home: ObjectId,
    /// The stable id of the block.
    pub block: String,
    /// The version of the block the annotation was made against.
    pub expect: BlockDigest,
}

/// A note on one block, made by an actor (and the run it ran in, if any).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Annotation {
    target: Target,
    body: String,
    creator: String,
    motivation: Motivation,
}

impl Annotation {
    /// A proposed change `body` of the block, made by `creator`. Only a put-back makes one, with the lift's actor. The creator is a CLAIM
    /// until the store stamps it from the door's actor (that is a card of the stored half): `Lift::new` takes any actor text and the type
    /// still deserializes, so this constructor alone does not prove who proposed.
    pub(crate) fn editing(
        home: ObjectId,
        block: String,
        expect: BlockDigest,
        body: String,
        creator: String,
    ) -> Self {
        Self {
            target: Target {
                home,
                block,
                expect,
            },
            body,
            creator,
            motivation: Motivation::Editing,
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

    /// Who made it.
    pub fn creator(&self) -> &str {
        &self.creator
    }

    /// Why it was made.
    pub fn motivation(&self) -> Motivation {
        self.motivation
    }

    /// A human accepts the proposal: the same put-back, with the annotation's `expect`. `accepter` is the person who accepts and
    /// `current` the digest of the block in the home now. A change since the proposal was made is a conflict.
    ///
    /// # Errors
    /// [`PutBackError::NotAllowed`] when the accepter may not write the home or is not acting as a person; [`PutBackError::Conflict`]
    /// when the block changed since.
    pub fn accept(
        &self,
        accepter: &str,
        acting: Acting,
        may_write_home: bool,
        current: &BlockDigest,
    ) -> Result<PutBack, PutBackError> {
        if acting != Acting::Person {
            return Err(PutBackError::NotAllowed);
        }
        Lift::new(
            self.target.home,
            self.target.block.clone(),
            self.target.expect,
            accepter,
        )
        .put_back(accepter, acting, may_write_home, current, self.body.clone())
    }
}
