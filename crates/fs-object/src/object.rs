//! [`Object`]: a value of a [`Kind`] with its id and revision, and the one set of record words.
//!
//! Pattern: Smart constructor + immutable value — the only ways to get an `Object` run the check, and every record
//! word is an INHERENT method (a provided trait method could be overridden by a kind). The words build a
//! [`WritePlan`] and touch no store: the write stays behind the guard.

use std::fmt;
use std::marker::PhantomData;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::kind::{CheckToken, Kind};
use crate::words::{MakeError, Refusal, Refused, Word, WordError, WritePlan};
use crate::{Marking, ObjectId, Revision};

/// An object after a record word, together with what the word wants written.
pub struct Planned<K: Kind> {
    /// The object as it is after the plan is written.
    pub object: Object<K>,
    /// What to write.
    pub plan: WritePlan,
}

impl<K: Kind> Clone for Planned<K> {
    fn clone(&self) -> Self {
        Self {
            object: self.object.clone(),
            plan: self.plan.clone(),
        }
    }
}

impl<K: Kind> fmt::Debug for Planned<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Planned")
            .field("object", &self.object)
            .field("plan", &self.plan)
            .finish()
    }
}

impl<K: Kind> PartialEq for Planned<K> {
    fn eq(&self, other: &Self) -> bool {
        self.object == other.object && self.plan == other.plan
    }
}

/// A value of kind `K` with its id and revision. It exists only if its check passed.
///
/// No `Default`, no way to build one around [`Object::make`] or [`Object::restore_from`], and `Deserialize` goes through
/// the same check: an object that fails its check cannot exist.
pub struct Object<K: Kind> {
    id: ObjectId,
    revision: Revision,
    deleted: bool,
    value: K::Value,
    kind: PhantomData<K>,
}

impl<K: Kind> Clone for Object<K> {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            revision: self.revision,
            deleted: self.deleted,
            value: self.value.clone(),
            kind: PhantomData,
        }
    }
}

impl<K: Kind> fmt::Debug for Object<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mask = K::MARKING.mask();
        let mut shown = f.debug_struct("Object");
        shown
            .field("kind", &K::NAME)
            .field("id", &self.id)
            .field("revision", &self.revision)
            .field("deleted", &self.deleted);
        if K::MARKING.is_masked() {
            shown.field("value", &mask);
        } else {
            shown.field("value", &self.value);
        }
        shown.finish()
    }
}

impl<K: Kind> PartialEq for Object<K> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.revision == other.revision
            && self.deleted == other.deleted
            && self.value == other.value
    }
}

impl<K: Kind> Object<K> {
    /// Make a new object from a raw text: runs the check of the kind once; a text that fails makes no object.
    pub fn make(raw: &str) -> Result<Planned<K>, MakeError<K>> {
        if K::MARKING == Marking::Secret {
            return Err(MakeError::SecretNeedsVault);
        }
        let value = K::check(&CheckToken::new(), raw)
            .map_err(|why| MakeError::Problem(Refusal::new(why)))?;
        let object = Self {
            id: ObjectId::new(),
            revision: Revision::first(),
            deleted: false,
            value,
            kind: PhantomData,
        };
        let plan = object.plan(Word::Create, true);
        Ok(Planned { object, plan })
    }

    /// Read an object back from its stored parts: runs the check again (a stored text is not trusted blindly).
    ///
    /// A stored value that a newer check refuses is refused here; the caller decides what to do with the stored text.
    pub fn restore_from(
        id: ObjectId,
        revision: Revision,
        deleted: bool,
        text: &str,
    ) -> Result<Self, MakeError<K>> {
        if K::MARKING == Marking::Secret {
            return Err(MakeError::SecretNeedsVault);
        }
        let value = K::check(&CheckToken::new(), text)
            .map_err(|why| MakeError::Problem(Refusal::new(why)))?;
        Ok(Self {
            id,
            revision,
            deleted,
            value,
            kind: PhantomData,
        })
    }

    /// The id.
    pub fn id(&self) -> ObjectId {
        self.id
    }
    /// The revision.
    pub fn revision(&self) -> Revision {
        self.revision
    }
    /// Whether the object is deleted.
    pub fn is_deleted(&self) -> bool {
        self.deleted
    }
    /// The trusted value.
    pub fn value(&self) -> &K::Value {
        &self.value
    }
    /// The canonical text of the value.
    pub fn text(&self) -> String {
        K::text(&self.value)
    }

    /// Record word `Change`: a new value for a live object; the new text is checked.
    pub fn change(&self, raw: &str) -> Result<Planned<K>, WordError<K>> {
        if K::MARKING == Marking::Secret {
            return Err(WordError::SecretNeedsVault);
        }
        if self.deleted {
            return Err(WordError::State(Refused::Deleted));
        }
        let value = K::check(&CheckToken::new(), raw)
            .map_err(|why| WordError::Problem(Refusal::new(why)))?;
        let next = self.next(self.deleted, value);
        let plan = next.plan(Word::Change, true);
        Ok(Planned { object: next, plan })
    }

    /// Record word `Delete`: mark a live object deleted.
    pub fn delete(&self) -> Result<Planned<K>, Refused> {
        if self.deleted {
            return Err(Refused::Deleted);
        }
        let next = self.next(true, self.value.clone());
        let plan = next.plan(Word::Delete, false);
        Ok(Planned { object: next, plan })
    }

    /// Record word `Restore`: bring a deleted object back.
    pub fn restore(&self) -> Result<Planned<K>, Refused> {
        if !self.deleted {
            return Err(Refused::NotDeleted);
        }
        let next = self.next(false, self.value.clone());
        let plan = next.plan(Word::Restore, true);
        Ok(Planned { object: next, plan })
    }

    /// Record word `Purge`: remove a deleted object for good (the object itself stays as the last state).
    pub fn purge(&self) -> Result<Planned<K>, Refused> {
        if !self.deleted {
            return Err(Refused::NotDeleted);
        }
        let next = self.next(true, self.value.clone());
        let plan = next.plan(Word::Purge, false);
        Ok(Planned { object: next, plan })
    }

    fn next(&self, deleted: bool, value: K::Value) -> Self {
        Self {
            id: self.id,
            revision: self.revision.next(),
            deleted,
            value,
            kind: PhantomData,
        }
    }

    fn plan(&self, word: Word, with_text: bool) -> WritePlan {
        WritePlan::new(
            word,
            self.id,
            self.revision,
            with_text.then(|| self.text()),
            K::MARKING,
        )
    }
}

/// The stored form: id, revision, state, kind name, kind version and the canonical text.
#[derive(Serialize, Deserialize)]
struct Slot {
    id: ObjectId,
    revision: Revision,
    #[serde(default)]
    deleted: bool,
    kind: String,
    version: u32,
    text: String,
}

impl<K: Kind> Serialize for Object<K> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Slot {
            id: self.id,
            revision: self.revision,
            deleted: self.deleted,
            kind: K::NAME.to_owned(),
            version: K::VERSION,
            text: self.text(),
        }
        .serialize(serializer)
    }
}

impl<'de, K: Kind> Deserialize<'de> for Object<K> {
    /// Goes through the check: a stored text that fails it is an error, never an object.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let slot = Slot::deserialize(deserializer)?;
        if slot.kind != K::NAME {
            return Err(D::Error::custom(format!(
                "the kind is `{}`, expected `{}`",
                slot.kind,
                K::NAME
            )));
        }
        Self::restore_from(slot.id, slot.revision, slot.deleted, &slot.text)
            .map_err(D::Error::custom)
    }
}
