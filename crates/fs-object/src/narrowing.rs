//! The narrowing registry of a composite kind: where a program may add its own narrowing, and what it may never loosen.
//!
//! The word is `narrowing`, not `extension`: `extension` is the word of the hosts (a host extends the host kit) and of kinds (they extend `Object`).
//!
//! Pattern: Registry + Strategy (the narrowing is a function the registry calls in addition to the leaf's own check). This is the KIND
//! registry, not the component registry. A narrowing point is a slot name with a FLOOR (marking, sight, AI ceiling). A narrowing
//! below its floor is refused at install; a narrowing can only NARROW the check (its function runs AFTER the leaf's check and can only
//! refuse more, never accept what the leaf refused); and it is switched on by data or by the person (`Chooser`), never by itself:
//! install never activates.

use std::fmt;
use std::marker::PhantomData;

use crate::composite::CompositeKind;
use crate::declaration::{AiCeiling, Sight, Widens};
use crate::door::{Acting, Seat, StoreProof};
use crate::marking::Marking;

/// The least a narrowing on a point must be: marking at least this, sight within this, AI ceiling at most this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Floor {
    /// The weakest marking a narrowing may declare.
    pub marking: Marking,
    /// The widest sight a narrowing may declare.
    pub sight: Sight,
    /// The widest AI ceiling a narrowing may declare.
    pub ai_ceiling: AiCeiling,
}

/// A place in a composite kind where a narrowing may attach: a slot name and its floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NarrowingPoint {
    /// The slot the narrowing narrows.
    pub slot: &'static str,
    /// The floor of the point.
    pub floor: Floor,
}

/// A narrowing offered to a point. `narrow` returns whether the canonical text is still acceptable; it runs only on a text the leaf
/// already accepted, so it can only refuse more.
#[derive(Clone, Copy)]
pub struct Narrowing {
    /// The name of the narrowing (unique in the registry).
    pub name: &'static str,
    /// The slot it attaches to.
    pub slot: &'static str,
    /// Its marking.
    pub marking: Marking,
    /// Its sight.
    pub sight: Sight,
    /// Its AI ceiling.
    pub ai_ceiling: AiCeiling,
    /// The narrowing check.
    pub narrow: fn(&str) -> bool,
    /// Why it refuses, as fixed text (never a value): the answer names this when the narrowing says no.
    pub reason: &'static str,
}

impl fmt::Debug for Narrowing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Narrowing({} on {})", self.name, self.slot)
    }
}

/// Who switched a narrowing on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Chooser {
    /// A rule in data (a declaration of the deployment, read from the store).
    Data,
    /// The person.
    Person,
}

/// The right to switch a narrowing on or off, proven and not claimed: by a person's seat that holds the write right, or by a stored row
/// read behind a [`StoreProof`]. There is no other way to build one, so an AI seat, a bot, a run or the narrowing itself cannot.
#[derive(Debug)]
pub struct Authority(Chooser);

impl Authority {
    /// The authority of a person: the seat must act as a person and the door must have found a write right on the home.
    ///
    /// # Errors
    /// `NotAPerson` for an AI seat, a bot, a run or a job; `NoWriteRight` when the door found no write right.
    pub fn person(seat: &Seat) -> Result<Self, NarrowingError> {
        if seat.acting() != Acting::Person {
            return Err(NarrowingError::NotAPerson);
        }
        if !seat.may_write() {
            return Err(NarrowingError::NoWriteRight);
        }
        Ok(Self(Chooser::Person))
    }

    /// The authority of a rule in data: the proof that the choice is a stored row the door wrote.
    #[must_use]
    pub fn data(_proof: StoreProof) -> Self {
        Self(Chooser::Data)
    }
}

/// Why a narrowing is refused at install or at activation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NarrowingError {
    /// The kind has no narrowing point on this slot.
    NoPoint,
    /// A narrowing of this name is installed already.
    Duplicate,
    /// The narrowing is below the floor of its point.
    BelowFloor(Widens),
    /// No narrowing of this name is installed.
    Unknown,
    /// The seat acts as an AI seat, a bot, a run or a job: only a person may choose.
    NotAPerson,
    /// The door found no write right for the person.
    NoWriteRight,
}

impl fmt::Display for NarrowingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoPoint => f.write_str("no narrowing point on this slot"),
            Self::Duplicate => f.write_str("a narrowing of this name is installed"),
            Self::BelowFloor(why) => write!(f, "below the floor of the point ({why:?})"),
            Self::Unknown => f.write_str("no such narrowing"),
            Self::NotAPerson => f.write_str("only a person may choose a narrowing"),
            Self::NoWriteRight => f.write_str("the person has no write right here"),
        }
    }
}

impl std::error::Error for NarrowingError {}

/// The installed narrowings of one composite kind, and which are switched on.
pub struct NarrowingRegistry<C: CompositeKind> {
    installed: Vec<(Narrowing, Option<Chooser>)>,
    kind: PhantomData<C>,
}

impl<C: CompositeKind> Default for NarrowingRegistry<C> {
    fn default() -> Self {
        Self {
            installed: Vec::new(),
            kind: PhantomData,
        }
    }
}

impl<C: CompositeKind> fmt::Debug for NarrowingRegistry<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.installed.iter().map(|(e, on)| (e.name, on.is_some())))
            .finish()
    }
}

impl<C: CompositeKind> NarrowingRegistry<C> {
    /// An empty registry: nothing installed, nothing on.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Install a narrowing (switched OFF). Refused when the kind has no point on its slot, the name is taken, or it is below the floor.
    ///
    /// # Errors
    /// [`NarrowingError`].
    pub fn install(&mut self, narrowing: Narrowing) -> Result<(), NarrowingError> {
        let point = C::NARROWING_POINTS
            .iter()
            .find(|p| p.slot == narrowing.slot)
            .ok_or(NarrowingError::NoPoint)?;
        if self.installed.iter().any(|(e, _)| e.name == narrowing.name) {
            return Err(NarrowingError::Duplicate);
        }
        if narrowing.marking < point.floor.marking {
            return Err(NarrowingError::BelowFloor(Widens::Marking));
        }
        if !narrowing.sight.is_within(&point.floor.sight) {
            return Err(NarrowingError::BelowFloor(Widens::Sight));
        }
        if narrowing.ai_ceiling > point.floor.ai_ceiling {
            return Err(NarrowingError::BelowFloor(Widens::AiCeiling));
        }
        self.installed.push((narrowing, None));
        Ok(())
    }

    /// Switch an installed narrowing on, with a proven authority (a person's seat with the write right, or a stored row).
    ///
    /// # Errors
    /// `Unknown` when no narrowing of this name is installed.
    pub fn activate(&mut self, name: &str, by: &Authority) -> Result<(), NarrowingError> {
        self.set(name, Some(by.0))
    }

    /// Switch a narrowing off (this loosens the check, so it needs the same proven authority).
    ///
    /// # Errors
    /// `Unknown` when no narrowing of this name is installed.
    pub fn deactivate(&mut self, name: &str, _by: &Authority) -> Result<(), NarrowingError> {
        self.set(name, None)
    }

    fn set(&mut self, name: &str, to: Option<Chooser>) -> Result<(), NarrowingError> {
        let entry = self
            .installed
            .iter_mut()
            .find(|(e, _)| e.name == name)
            .ok_or(NarrowingError::Unknown)?;
        entry.1 = to;
        Ok(())
    }

    /// Who switched `name` on, `None` when it is off or not installed.
    #[must_use]
    pub fn chosen_by(&self, name: &str) -> Option<Chooser> {
        self.installed
            .iter()
            .find(|(e, _)| e.name == name)
            .and_then(|(_, on)| *on)
    }

    /// The decision of every narrowing that is ON for `slot` about `text`, which the leaf already accepted: `Ok` or the FIRST narrowing
    /// that refuses, by name and fixed reason (never the value). It can only refuse more; with none on it is `Ok`.
    ///
    /// # Errors
    /// [`Refusal`] naming the narrowing that said no.
    pub fn decide(&self, slot: &str, text: &str) -> Result<(), NarrowingRefusal> {
        self.installed
            .iter()
            .filter(|(e, on)| e.slot == slot && on.is_some())
            .find(|(e, _)| !(e.narrow)(text))
            .map_or(Ok(()), |(e, _)| {
                Err(NarrowingRefusal {
                    narrowing: e.name,
                    reason: e.reason,
                })
            })
    }
}

/// The answer of a narrowing that says no: which one, and its fixed reason. Never the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NarrowingRefusal {
    /// The name of the narrowing that refused.
    pub narrowing: &'static str,
    /// Its fixed reason.
    pub reason: &'static str,
}

impl fmt::Display for NarrowingRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "narrowing `{}`: {}", self.narrowing, self.reason)
    }
}

impl std::error::Error for NarrowingRefusal {}
