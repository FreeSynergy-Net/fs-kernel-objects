//! The parts of a composite: [`Slots`] (the canonical texts of leaf objects, by slot), [`SlotRow`] (the stored form, with the kind and
//! its version) and why a put or a stored row is refused. Debug shows names and counts, never a value.
//!
//! Pattern: Value Object + smart constructors. `Slots::put` takes an OBJECT, not a text (the proof that its own check passed);
//! `Slots::from_rows` rebuilds the parts from stored rows and lets the kind crate re-run the leaf's own check on every row.

use std::fmt;
use std::marker::PhantomData;

use crate::composite::CompositeKind;
use crate::{Kind, Object, ObjectId};

/// Why a value cannot be put into a slot.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SlotError {
    /// The composite has no slot of this name.
    Unknown(&'static str),
    /// The slot holds another kind of leaf.
    WrongKind {
        /// The slot.
        slot: &'static str,
        /// The kind the slot holds.
        expected: &'static str,
    },
    /// The slot holds one value and has one already.
    NotMultiple(&'static str),
    /// A stored row names a slot the kind does not declare.
    UnknownStored(String),
    /// The slot rule is wider than the declaration of the composite it points to.
    Wider(&'static str, crate::Widens),
    /// A stored row names another kind than the slot holds.
    WrongStoredKind {
        /// The slot.
        slot: &'static str,
        /// The kind the row names.
        found: String,
    },
}

impl fmt::Display for SlotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(slot) => write!(f, "no slot `{slot}`"),
            Self::WrongKind { slot, expected } => write!(f, "slot `{slot}` holds `{expected}`"),
            Self::NotMultiple(slot) => write!(f, "slot `{slot}` holds one value"),
            Self::Wider(slot, _) => write!(f, "slot `{slot}` is wider than its target"),
            Self::UnknownStored(_) => {
                f.write_str("a stored row names a slot the kind does not declare")
            }
            Self::WrongStoredKind { slot, .. } => {
                write!(f, "a stored row of slot `{slot}` names another kind")
            }
        }
    }
}

impl std::error::Error for SlotError {}

/// What a stored slot value is. The column that holds it is fixed by the declared storage kind of the leaf, never guessed from the value.
/// Whole numbers, decimals, instants and flags are added when the first leaf that needs one arrives (an added column, no migration).
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SlotValue {
    /// The canonical text of a leaf kind whose storage is text.
    Text(String),
    /// A reference to another object: its id and the NAME of the kind it must be (checked at write and at read).
    Ref {
        /// The target object.
        id: ObjectId,
        /// The kind the target must have.
        kind: String,
    },
}

impl fmt::Debug for SlotValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(_) => f.write_str("Text(masked)"),
            Self::Ref { kind, .. } => write!(f, "Ref({kind}, masked)"),
        }
    }
}

/// One stored part of a composite: the slot, the NAME and version of the leaf kind and the value. This is the form a store keeps and a
/// write plan carries; the value is never shown in `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct SlotRow {
    /// The slot name.
    pub slot: String,
    /// The `NAME` of the leaf kind.
    pub kind: String,
    /// The `VERSION` of the leaf kind when the value was put.
    pub kind_version: u32,
    /// The value.
    pub value: SlotValue,
}

impl fmt::Debug for SlotRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "SlotRow({}: {} v{}, masked)",
            self.slot, self.kind, self.kind_version
        )
    }
}

/// The parts of a composite: the canonical texts of leaf objects, by slot. Debug shows names and counts, never a value.
pub struct Slots<C: CompositeKind> {
    pub(crate) parts: Vec<(&'static str, Vec<String>, Vec<u32>)>,
    /// The references of the reference slots (`reference.rs`): the slot, the target ids and the target kind's version when put.
    pub(crate) refs: Vec<(&'static str, Vec<ObjectId>, Vec<u32>)>,
    kind: PhantomData<C>,
}

impl<C: CompositeKind> Clone for Slots<C> {
    fn clone(&self) -> Self {
        Self {
            parts: self.parts.clone(),
            refs: self.refs.clone(),
            kind: PhantomData,
        }
    }
}

impl<C: CompositeKind> Default for Slots<C> {
    fn default() -> Self {
        Self {
            parts: Vec::new(),
            refs: Vec::new(),
            kind: PhantomData,
        }
    }
}

impl<C: CompositeKind> fmt::Debug for Slots<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut shown = f.debug_map();
        for (slot, texts, _) in &self.parts {
            shown.entry(slot, &texts.len());
        }
        for (slot, ids, _) in &self.refs {
            shown.entry(slot, &ids.len());
        }
        shown.finish()
    }
}

impl<C: CompositeKind> Slots<C> {
    /// No parts yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Put a leaf object into `slot`. Taking the object (not a text) is the proof that its own check passed.
    pub fn put<K: Kind>(
        &mut self,
        slot: &'static str,
        part: &Object<K>,
    ) -> Result<&mut Self, SlotError> {
        let spec = C::SLOTS
            .iter()
            .find(|s| s.name == slot)
            .ok_or(SlotError::Unknown(slot))?;
        if spec.kind != K::NAME {
            return Err(SlotError::WrongKind {
                slot: spec.name,
                expected: spec.kind,
            });
        }
        let at = self.parts.iter().position(|(name, _, _)| *name == slot);
        match at {
            Some(_) if !spec.multiple => return Err(SlotError::NotMultiple(spec.name)),
            Some(i) => {
                self.parts[i].1.push(part.text());
                self.parts[i].2.push(K::VERSION);
            }
            None => self
                .parts
                .push((spec.name, vec![part.text()], vec![K::VERSION])),
        }
        Ok(self)
    }

    /// Rebuild the parts from stored rows, in the order of the rows. Refuses a slot the kind does not declare, a kind name that is not
    /// the slot's, and a second value in a slot that holds one. `recheck` is run on EVERY row with the slot, the kind name and the text:
    /// the composite does not know its leaf kinds (it names them), so the kind crate re-runs the leaf's own check there; a row it
    /// refuses refuses the whole read. A stored value is checked again, never trusted and never rewritten.
    ///
    /// # Errors
    /// [`SlotError`], or `Rejected` (the row a `recheck` refused, by position).
    pub fn from_rows(
        rows: &[SlotRow],
        recheck: impl Fn(&SlotRow) -> bool,
    ) -> Result<Self, RowError> {
        let mut parts: Vec<(&'static str, Vec<String>, Vec<u32>)> = Vec::new();
        let mut refs: Vec<(&'static str, Vec<ObjectId>, Vec<u32>)> = Vec::new();
        for (at, row) in rows.iter().enumerate() {
            if C::REFERENCES.iter().any(|r| r.name == row.slot) {
                crate::reference::take_row::<C>(&mut refs, row)?;
                continue;
            }
            let spec = C::SLOTS
                .iter()
                .find(|s| s.name == row.slot)
                .ok_or_else(|| RowError::Slot(SlotError::UnknownStored(row.slot.clone())))?;
            if spec.kind != row.kind {
                return Err(RowError::Slot(SlotError::WrongStoredKind {
                    slot: spec.name,
                    found: row.kind.clone(),
                }));
            }
            // a leaf slot holds a text; a reference where a leaf is declared is no row of this kind (reference slots come with their own head)
            let SlotValue::Text(text) = &row.value else {
                return Err(RowError::Slot(SlotError::WrongStoredKind {
                    slot: spec.name,
                    found: row.kind.clone(),
                }));
            };
            if !recheck(row) {
                return Err(RowError::Rejected(at));
            }
            match parts.iter().position(|(name, _, _)| *name == spec.name) {
                Some(_) if !spec.multiple => {
                    return Err(RowError::Slot(SlotError::NotMultiple(spec.name)));
                }
                Some(i) => {
                    parts[i].1.push(text.clone());
                    parts[i].2.push(row.kind_version);
                }
                None => parts.push((spec.name, vec![text.clone()], vec![row.kind_version])),
            }
        }
        Ok(Self {
            parts,
            refs,
            kind: PhantomData,
        })
    }

    /// The rows of these parts, slot by slot in the order of the kind's slots (the form a store keeps).
    pub fn rows(&self) -> Vec<SlotRow> {
        let mut out = Vec::new();
        for spec in C::SLOTS {
            if let Some((_, texts, versions)) = self.parts.iter().find(|(n, _, _)| *n == spec.name)
            {
                for (text, version) in texts.iter().zip(versions) {
                    out.push(SlotRow {
                        slot: spec.name.to_owned(),
                        kind: spec.kind.to_owned(),
                        kind_version: *version,
                        value: SlotValue::Text(text.clone()),
                    });
                }
            }
        }
        crate::reference::push_rows::<C>(&self.refs, &mut out);
        out
    }

    /// The texts in `slot`, in the order they were put (for the check of the composite).
    pub fn texts(&self, slot: &str) -> &[String] {
        self.parts
            .iter()
            .find(|(name, _, _)| *name == slot)
            .map_or(&[], |(_, texts, _)| texts.as_slice())
    }
}

/// Why stored rows are no parts of the composite.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RowError {
    /// The rows break the shape of the kind.
    Slot(SlotError),
    /// The kind crate refused the row at this position when it re-ran the leaf's check.
    Rejected(usize),
}
