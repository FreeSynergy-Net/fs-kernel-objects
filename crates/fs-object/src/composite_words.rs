//! The record words of a composite: make, restore from stored parts, change, delete, restore and purge, the same set as an object.
//!
//! Pattern: Smart constructor + inherent words that return a write plan and touch no store (like `Object`). The plan carries the
//! canonical text AND the slot rows; the store keeps the rows, the text is for compare and hash only. A composite never has a raw
//! constructor: it is made from slots (the leaf objects) or read back from stored parts, and the sealed check runs each time.

use std::fmt;

use crate::composite::{Composite, CompositeError, CompositeKind};
use crate::slots::Slots;
use crate::words::{Refused, Word, WritePlan};
use crate::{ObjectId, Revision};

/// A composite after a record word, together with what the word wants written.
pub struct CompositePlanned<C: CompositeKind> {
    /// The composite as it is after the plan is written.
    pub composite: Composite<C>,
    /// What to write.
    pub plan: WritePlan,
}

impl<C: CompositeKind> fmt::Debug for CompositePlanned<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CompositePlanned")
            .field("composite", &self.composite)
            .field("plan", &self.plan)
            .finish()
    }
}

/// Why a word on a composite is refused.
#[non_exhaustive]
pub enum CompositeWordError<C: CompositeKind> {
    /// The state does not allow the word (a deleted composite cannot change).
    State(Refused),
    /// The new slots do not make a composite of the kind.
    Composite(CompositeError<C>),
}

impl<C: CompositeKind> fmt::Debug for CompositeWordError<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::State(why) => f.debug_tuple("State").field(why).finish(),
            Self::Composite(why) => f.debug_tuple("Composite").field(why).finish(),
        }
    }
}

impl<C: CompositeKind> Composite<C> {
    /// Make a new composite from its slots: the required slots are there, the sealed check runs once; the plan is a `Create` with the
    /// slot rows.
    pub fn make_from_slots(slots: &Slots<C>) -> Result<CompositePlanned<C>, CompositeError<C>> {
        let value = Self::check(slots)?;
        let composite = Self {
            id: ObjectId::new(),
            revision: Revision::first(),
            deleted: false,
            value,
            slots: slots.clone(),
        };
        let plan = composite.plan(Word::Create, true);
        Ok(CompositePlanned { composite, plan })
    }

    /// Read a composite back from its stored parts (see `Slots::from_rows`): the check runs again, a stored value is not trusted blindly.
    pub fn restore_from(
        id: ObjectId,
        revision: Revision,
        deleted: bool,
        slots: &Slots<C>,
    ) -> Result<Self, CompositeError<C>> {
        let value = Self::check(slots)?;
        Ok(Self {
            id,
            revision,
            deleted,
            value,
            slots: slots.clone(),
        })
    }

    /// Record word `Change`: new slots for a live composite; they are checked as a whole.
    pub fn change(&self, slots: &Slots<C>) -> Result<CompositePlanned<C>, CompositeWordError<C>> {
        if self.deleted {
            return Err(CompositeWordError::State(Refused::Deleted));
        }
        let value = Self::check(slots).map_err(CompositeWordError::Composite)?;
        let next = Self {
            id: self.id,
            revision: self.revision.next(),
            deleted: false,
            value,
            slots: slots.clone(),
        };
        let plan = next.plan(Word::Change, true);
        Ok(CompositePlanned {
            composite: next,
            plan,
        })
    }

    /// Record word `Delete`: mark a live composite deleted.
    pub fn delete(&self) -> Result<CompositePlanned<C>, Refused> {
        if self.deleted {
            return Err(Refused::Deleted);
        }
        Ok(self.moved(true, Word::Delete, false))
    }

    /// Record word `Restore`: bring a deleted composite back.
    pub fn restore(&self) -> Result<CompositePlanned<C>, Refused> {
        if !self.deleted {
            return Err(Refused::NotDeleted);
        }
        Ok(self.moved(false, Word::Restore, true))
    }

    /// Record word `Purge`: remove a deleted composite for good (it stays as the last state).
    pub fn purge(&self) -> Result<CompositePlanned<C>, Refused> {
        if !self.deleted {
            return Err(Refused::NotDeleted);
        }
        Ok(self.moved(true, Word::Purge, false))
    }

    fn moved(&self, deleted: bool, word: Word, with_rows: bool) -> CompositePlanned<C> {
        let next = Self {
            id: self.id,
            revision: self.revision.next(),
            deleted,
            value: self.value.clone(),
            slots: self.slots.clone(),
        };
        let plan = next.plan(word, with_rows);
        CompositePlanned {
            composite: next,
            plan,
        }
    }

    fn plan(&self, word: Word, with_rows: bool) -> WritePlan {
        let plan = WritePlan::new(
            word,
            self.id,
            self.revision,
            with_rows.then(|| C::text(&self.value)),
            C::MARKING,
        );
        if with_rows {
            plan.with_rows(self.slots.rows())
        } else {
            plan
        }
    }
}
