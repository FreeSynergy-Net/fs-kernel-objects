//! A composite inside a composite (an address of a person): the slot holds a REFERENCE to the other composite object, never a copy.
//!
//! Pattern: Value Object + smart constructor (`Slots::put_ref`). A whole composite has its own identity, rights and history, so the
//! slot keeps only its id and the NAME and version of its kind. The rule of the slot may never be wider than the declaration of the
//! target kind (`ReferenceSpec::read_through`), so the sight and the AI ceiling of the target hold when it is read through the slot.
//! A reference has no foreign key in the store: a target that is gone reads as gone.

use crate::ObjectId;
use crate::composite::CompositeKind;
use crate::declaration::{SlotRule, Widens};
use crate::slots::{RowError, SlotError, SlotRow, SlotValue, Slots};

/// One reference slot of a composite: its name, the NAME of the composite kind it points to, how many, and its rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReferenceSpec {
    /// The slot name.
    pub name: &'static str,
    /// The `NAME` of the composite kind the slot points to.
    pub target: &'static str,
    /// Whether the slot holds a list.
    pub multiple: bool,
    /// Whether the composite needs at least one reference here.
    pub required: bool,
    /// Marking, sight and share of the slot: never wider than the target kind's declaration.
    pub rule: SlotRule,
}

impl ReferenceSpec {
    /// The rule that holds when the target `T` is read through this slot: the slot's own rule, if it is still no wider than the
    /// declaration of `T` (a target kind that became stricter than the slot makes the read fail closed).
    ///
    /// # Errors
    /// [`Widens`] naming what is wider than the target.
    pub fn read_through<T: crate::Declared>(&self) -> Result<SlotRule, Widens> {
        self.rule.within::<T>().map(|()| self.rule)
    }
}

impl<C: CompositeKind> Slots<C> {
    /// Put a reference to a composite of kind `T` into the reference slot `slot`. Refused when the composite has no such slot, the slot
    /// points to another kind, holds one and has one, or its rule is wider than `T`'s declaration.
    ///
    /// # Errors
    /// [`SlotError`].
    pub fn put_ref<T: CompositeKind>(
        &mut self,
        slot: &'static str,
        target: ObjectId,
    ) -> Result<&mut Self, SlotError> {
        let spec = C::REFERENCES
            .iter()
            .find(|r| r.name == slot)
            .ok_or(SlotError::Unknown(slot))?;
        if spec.target != T::NAME {
            return Err(SlotError::WrongKind {
                slot: spec.name,
                expected: spec.target,
            });
        }
        spec.read_through::<T>()
            .map_err(|why| SlotError::Wider(spec.name, why))?;
        match self.refs.iter_mut().find(|(name, _, _)| *name == slot) {
            Some(_) if !spec.multiple => return Err(SlotError::NotMultiple(spec.name)),
            Some((_, ids, versions)) => {
                ids.push(target);
                versions.push(T::VERSION);
            }
            None => self.refs.push((spec.name, vec![target], vec![T::VERSION])),
        }
        Ok(self)
    }

    /// The targets in the reference slot `slot`, in the order they were put.
    pub fn refs(&self, slot: &str) -> &[ObjectId] {
        self.refs
            .iter()
            .find(|(name, _, _)| *name == slot)
            .map_or(&[], |(_, ids, _)| ids.as_slice())
    }
}

/// Take a stored reference row of a reference slot: the row must be a reference, name the slot's target kind, and keep the count rules.
pub(crate) fn take_row<C: CompositeKind>(
    refs: &mut Vec<(&'static str, Vec<ObjectId>, Vec<u32>)>,
    row: &SlotRow,
) -> Result<(), RowError> {
    let Some(spec) = C::REFERENCES.iter().find(|r| r.name == row.slot) else {
        return Err(RowError::Slot(SlotError::UnknownStored(row.slot.clone())));
    };
    let wrong = || {
        RowError::Slot(SlotError::WrongStoredKind {
            slot: spec.name,
            found: row.kind.clone(),
        })
    };
    let SlotValue::Ref { id, kind } = &row.value else {
        return Err(wrong());
    };
    if spec.target != row.kind || spec.target != kind {
        return Err(wrong());
    }
    match refs.iter_mut().find(|(name, _, _)| *name == spec.name) {
        Some(_) if !spec.multiple => Err(RowError::Slot(SlotError::NotMultiple(spec.name))),
        Some((_, ids, versions)) => {
            ids.push(*id);
            versions.push(row.kind_version);
            Ok(())
        }
        None => {
            refs.push((spec.name, vec![*id], vec![row.kind_version]));
            Ok(())
        }
    }
}

/// Append the reference rows, slot by slot in the order of the kind's reference slots.
pub(crate) fn push_rows<C: CompositeKind>(
    refs: &[(&'static str, Vec<ObjectId>, Vec<u32>)],
    out: &mut Vec<SlotRow>,
) {
    for spec in C::REFERENCES {
        if let Some((_, ids, versions)) = refs.iter().find(|(n, _, _)| *n == spec.name) {
            for (id, version) in ids.iter().zip(versions) {
                out.push(SlotRow {
                    slot: spec.name.to_owned(),
                    kind: spec.target.to_owned(),
                    kind_version: *version,
                    value: SlotValue::Ref {
                        id: *id,
                        kind: spec.target.to_owned(),
                    },
                });
            }
        }
    }
}
