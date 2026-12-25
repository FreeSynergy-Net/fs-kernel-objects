//! What only the DOOR can make: the proofs and the [`Seat`], the facts about one request that decide a put-back.
//!
//! Pattern: sealed proof tokens + one value per request. [`DoorProof`], [`InPerson`] and [`StoreProof`] have a private field, no
//! `Clone`, no `Default`, no serde, and are consumed by value. They can be made only behind the Cargo feature `door-mint`, which is a
//! GATE and not the type system (a feature is no seal): the doors check lets only the object host enable it in a release build and
//! has a red row with a planted consumer. A [`Seat`] is made per request and for ONE home: it is never stored, never cloned, never
//! serialized. An AI seat cannot become a person: the only path to [`Acting::Person`] is [`Seat::person`] with an [`InPerson`].

use crate::{ActorId, ObjectId};

/// Who is acting: a person, or an AI seat, a bot, a run or a job. The door decides this, never the caller's word about itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Acting {
    /// A person.
    Person,
    /// An AI seat, a bot, a run or a job.
    Ai,
}

/// The proof that the door made this request's facts. Only the door mints it.
#[derive(Debug)]
pub struct DoorProof(());

/// The proof that a person is present in person (a human decision at the door). Only the door mints it, and only then.
#[derive(Debug)]
pub struct InPerson(());

/// The proof that a stored row was written by the door (it is the store reading its own column). Only the door mints it.
#[derive(Debug)]
pub struct StoreProof(());

#[cfg(feature = "door-mint")]
impl DoorProof {
    /// Mint the proof. Behind the feature `door-mint`, enabled by the object host only.
    pub fn mint() -> Self {
        Self(())
    }
}

#[cfg(feature = "door-mint")]
impl InPerson {
    /// Mint the proof. Behind the feature `door-mint`, enabled by the object host only, and only for a person present in person.
    pub fn mint() -> Self {
        Self(())
    }
}

#[cfg(feature = "door-mint")]
impl StoreProof {
    /// Mint the proof. Behind the feature `door-mint`, enabled by the object host only.
    pub fn mint() -> Self {
        Self(())
    }
}

/// The facts of ONE request about ONE home container: who acts, as what, in which run, and whether the door found a write right on
/// that home. Private fields; built only through [`Seat::person`] and [`Seat::ai`].
#[derive(Debug)]
pub struct Seat {
    actor: ActorId,
    acting: Acting,
    run: Option<String>,
    home: ObjectId,
    may_write_home: bool,
}

impl Seat {
    /// The seat of a person present in person. This is the only way to [`Acting::Person`].
    pub fn person(
        actor: ActorId,
        home: ObjectId,
        may_write_home: bool,
        _proof: DoorProof,
        _in_person: InPerson,
    ) -> Self {
        Self {
            actor,
            acting: Acting::Person,
            run: None,
            home,
            may_write_home,
        }
    }

    /// The seat of an AI seat, a bot, a run or a job. Name its run with [`Seat::in_run`].
    pub fn ai(actor: ActorId, home: ObjectId, may_write_home: bool, _proof: DoorProof) -> Self {
        Self {
            actor,
            acting: Acting::Ai,
            run: None,
            home,
            may_write_home,
        }
    }

    /// Name the run an AI seat acts in (text until a lower run id exists; a card). A person's seat has no run: the call changes
    /// nothing there, so a person's annotation never carries one.
    #[must_use]
    pub fn in_run(mut self, run: impl Into<String>) -> Self {
        if self.acting == Acting::Ai {
            self.run = Some(run.into());
        }
        self
    }

    /// Who acts.
    pub fn actor(&self) -> ActorId {
        self.actor
    }

    /// As what.
    pub fn acting(&self) -> Acting {
        self.acting
    }

    /// The run, for an AI seat.
    pub fn run(&self) -> Option<&str> {
        self.run.as_deref()
    }

    /// The home container this seat is for.
    pub fn home(&self) -> ObjectId {
        self.home
    }

    /// Whether the door found a write right on that home.
    pub(crate) fn may_write(&self) -> bool {
        self.may_write_home
    }
}
