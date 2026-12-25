//! The person's share choices per part of a composite: DATA of the record that the door reads, never a const.
//!
//! Pattern: Value Object + smart constructor. The kind only declares what MAY be shared (`SlotRule::share`); the choice is made per
//! part (slot and position) and kept as rows. Fail closed: a part without a chosen row is not shared, and a slot declared
//! `Share::Never` refuses the row at the choice and again when stored rows are read back. `left_out` names slots only, never values.

use std::fmt;
use std::marker::PhantomData;

use crate::composite::CompositeKind;
use crate::declaration::Share;
use crate::slots::{SlotRow, Slots};

/// Why a share choice is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ShareError {
    /// The composite has no slot of this name.
    Unknown(String),
    /// The slot is declared `Share::Never`: no choice can share it.
    Never(&'static str),
}

impl fmt::Display for ShareError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(_) => f.write_str("the composite has no such slot"),
            Self::Never(slot) => write!(f, "slot `{slot}` is never shared"),
        }
    }
}

impl std::error::Error for ShareError {}

/// The stored form of one choice: the part (slot and position inside the slot) and whether it is shared.
#[derive(Clone, PartialEq, Eq)]
pub struct ShareRow {
    /// The slot name.
    pub slot: String,
    /// The position of the part inside its slot (0 for a slot that holds one value).
    pub seq: u32,
    /// Whether the person shares this part.
    pub shared: bool,
}

impl fmt::Debug for ShareRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ShareRow({}[{}]: {})", self.slot, self.seq, self.shared)
    }
}

/// What an export may take: the shared parts, and the names of the slots that kept something back.
#[derive(Debug, PartialEq, Eq)]
pub struct SharedView {
    /// The parts the person chose to share, in the order of the kind's slots.
    pub rows: Vec<SlotRow>,
    /// The slots that have at least one part left out (a name only, never a value), in the order of the kind's slots.
    pub left_out: Vec<&'static str>,
}

/// The share choices of one composite object.
pub struct ShareChoices<C: CompositeKind> {
    rows: Vec<ShareRow>,
    kind: PhantomData<C>,
}

impl<C: CompositeKind> Clone for ShareChoices<C> {
    fn clone(&self) -> Self {
        Self {
            rows: self.rows.clone(),
            kind: PhantomData,
        }
    }
}

impl<C: CompositeKind> Default for ShareChoices<C> {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            kind: PhantomData,
        }
    }
}

impl<C: CompositeKind> fmt::Debug for ShareChoices<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(&self.rows).finish()
    }
}

impl<C: CompositeKind> ShareChoices<C> {
    /// No choice yet: nothing is shared.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The person chooses to share (or not to share) the part at `seq` of `slot`; a second choice for the same part replaces the first.
    ///
    /// # Errors
    /// `Unknown` when the kind has no such slot, `Never` when the slot is declared `Share::Never`.
    pub fn choose(&mut self, slot: &str, seq: u32, shared: bool) -> Result<(), ShareError> {
        let spec = C::SLOTS
            .iter()
            .find(|s| s.name == slot)
            .ok_or_else(|| ShareError::Unknown(slot.to_owned()))?;
        if spec.rule.share == Share::Never {
            return Err(ShareError::Never(spec.name));
        }
        match self
            .rows
            .iter_mut()
            .find(|r| r.slot == slot && r.seq == seq)
        {
            Some(row) => row.shared = shared,
            None => self.rows.push(ShareRow {
                slot: slot.to_owned(),
                seq,
                shared,
            }),
        }
        Ok(())
    }

    /// Rebuild the choices from stored rows; a row for an unknown slot or a `Never` slot is refused (never repaired).
    ///
    /// # Errors
    /// The first refused row.
    pub fn from_rows(rows: &[ShareRow]) -> Result<Self, ShareError> {
        let mut out = Self::new();
        for row in rows {
            out.choose(&row.slot, row.seq, row.shared)?;
        }
        Ok(out)
    }

    /// The rows of the choices (the form a store keeps), in the order they were first chosen.
    #[must_use]
    pub fn rows(&self) -> Vec<ShareRow> {
        self.rows.clone()
    }

    /// The choices that survive a change of the parts: a choice is kept only when the part at the same position of the same slot is
    /// EQUAL before and after (kind, version and value). A choice follows a position, so an edited part, a reordered list or a removal
    /// that shifts the later parts drops the choice of every part that is no longer the one the person chose (fail closed: not shared).
    /// Call it for every `Change` and store the result; the digest of a sensitive value is never stored to tie a choice to its part.
    #[must_use]
    pub fn kept_after(&self, before: &Slots<C>, after: &Slots<C>) -> Self {
        let part = |slots: &Slots<C>, slot: &str, seq: u32| {
            slots
                .rows()
                .into_iter()
                .filter(|r| r.slot == slot)
                .nth(usize::try_from(seq).unwrap_or(usize::MAX))
        };
        Self {
            rows: self
                .rows
                .iter()
                .filter(|c| {
                    let was = part(before, &c.slot, c.seq);
                    was.is_some() && was == part(after, &c.slot, c.seq)
                })
                .cloned()
                .collect(),
            kind: PhantomData,
        }
    }

    /// What an export may take from `slots`: only the parts chosen as shared in a slot that is still `Eligible`; everything else is
    /// left out and only its slot name is reported.
    #[must_use]
    pub fn view(&self, slots: &Slots<C>) -> SharedView {
        let mut rows = Vec::new();
        let mut left_out: Vec<&'static str> = Vec::new();
        for spec in C::SLOTS {
            for (at, row) in slots
                .rows()
                .into_iter()
                .filter(|r| r.slot == spec.name)
                .enumerate()
            {
                let seq = u32::try_from(at).unwrap_or(u32::MAX);
                let chosen = spec.rule.share == Share::Eligible
                    && self
                        .rows
                        .iter()
                        .any(|c| c.slot == spec.name && c.seq == seq && c.shared);
                if chosen {
                    rows.push(row);
                } else if !left_out.contains(&spec.name) {
                    left_out.push(spec.name);
                }
            }
        }
        SharedView { rows, left_out }
    }
}
