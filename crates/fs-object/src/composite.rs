//! [`CompositeKind`]: a kind made of slots (each slot holds objects of a leaf kind); [`Composite`]: its object.
//!
//! Pattern: Smart constructor + sealed Template method, as for a leaf kind. A composite has no raw text: its parts are
//! objects that already passed their own check, put into [`Slots`] (a slot takes an `Object<Leaf>`, never a text), and
//! [`Composite::make_from_slots`] runs the sealed [`CompositeKind::check_slots`] once. There is no other way to make one.

use std::fmt;

use crate::kind::{CheckToken, Declared};
use crate::slots::Slots;
use crate::{Marking, ObjectId, Revision, SlotRule, declaration_of};

/// One slot of a composite: its name, the NAME of the leaf kind it holds, how many, and its rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotSpec {
    /// The slot name (the field of the composite).
    pub name: &'static str,
    /// The `NAME` of the leaf kind the slot holds.
    pub kind: &'static str,
    /// Whether the slot holds a list.
    pub multiple: bool,
    /// Whether the composite needs at least one value here.
    pub required: bool,
    /// Marking, sight and share of the slot: never weaker than the leaf kind (`SlotRule::within`).
    pub rule: SlotRule,
}

/// A kind made of slots. The kind implements the check over the slots; only the contract calls it.
pub trait CompositeKind: Declared + Sized {
    /// The slots, in their order.
    const SLOTS: &'static [SlotSpec];
    /// The slots that hold a REFERENCE to another composite (an address of a person), in their order; none by default.
    const REFERENCES: &'static [crate::reference::ReferenceSpec] = &[];
    /// The places where a program may attach a narrowing (the kind registry); none by default (fail closed).
    const NARROWING_POINTS: &'static [crate::narrowing::NarrowingPoint] = &[];
    /// The parsed, trusted value of the whole.
    type Value: Clone + fmt::Debug + PartialEq;
    /// Why the slots are no value of this kind.
    type Problem: fmt::Debug + fmt::Display;

    /// The cross-slot rules ("a name or one contact is given"). Called only by the contract (the token cannot be built elsewhere).
    fn check_slots(token: &CheckToken, slots: &Slots<Self>) -> Result<Self::Value, Self::Problem>;

    /// The ordered text of the whole: for compare and hash only, never parsed back.
    fn text(value: &Self::Value) -> String;
}

/// Why a composite could not be made.
#[non_exhaustive]
pub enum CompositeError<C: CompositeKind> {
    /// A required slot has no value.
    Missing(&'static str),
    /// The composite is of a secret kind: refused until the vault path exists.
    SecretNeedsVault,
    /// The cross-slot check refused (held privately: a masked kind gives nothing back).
    Problem(Held<C>),
}

/// The problem of a check, readable only where the kind is open.
pub struct Held<C: CompositeKind>(C::Problem);

impl<C: CompositeKind> Held<C> {
    /// The problem, or `None` where the kind is sensitive or secret.
    pub fn problem(&self) -> Option<&C::Problem> {
        (!C::MARKING.is_masked()).then_some(&self.0)
    }
}

impl<C: CompositeKind> fmt::Debug for CompositeError<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(slot) => write!(f, "Missing({slot})"),
            Self::SecretNeedsVault => f.write_str("SecretNeedsVault"),
            Self::Problem(held) if C::MARKING.is_masked() => {
                let _ = held;
                f.write_str("Problem(masked)")
            }
            Self::Problem(held) => write!(f, "Problem({:?})", held.0),
        }
    }
}

/// A value of composite kind `C` with its id and revision. It exists only if its slots passed the check.
pub struct Composite<C: CompositeKind> {
    pub(crate) id: ObjectId,
    pub(crate) revision: Revision,
    pub(crate) deleted: bool,
    pub(crate) value: C::Value,
    pub(crate) slots: Slots<C>,
}

impl<C: CompositeKind> fmt::Debug for Composite<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut shown = f.debug_struct("Composite");
        shown
            .field("kind", &C::NAME)
            .field("id", &self.id)
            .field("revision", &self.revision)
            .field("deleted", &self.deleted);
        if C::MARKING.is_masked() {
            shown.field("value", &C::MARKING.mask());
        } else {
            shown.field("value", &self.value);
        }
        shown.finish_non_exhaustive()
    }
}

impl<C: CompositeKind> Composite<C> {
    /// Check the slots: every required slot has a value, then the sealed check of the kind runs once.
    pub(crate) fn check(slots: &Slots<C>) -> Result<C::Value, CompositeError<C>> {
        if C::MARKING == Marking::Secret {
            return Err(CompositeError::SecretNeedsVault);
        }
        for spec in C::SLOTS.iter().filter(|s| s.required) {
            if slots.texts(spec.name).is_empty() {
                return Err(CompositeError::Missing(spec.name));
            }
        }
        for spec in C::REFERENCES.iter().filter(|r| r.required) {
            if slots.refs(spec.name).is_empty() {
                return Err(CompositeError::Missing(spec.name));
            }
        }
        C::check_slots(&CheckToken::new(), slots).map_err(|why| CompositeError::Problem(Held(why)))
    }

    /// The id.
    pub fn id(&self) -> ObjectId {
        self.id
    }

    /// The revision.
    pub fn revision(&self) -> Revision {
        self.revision
    }

    /// Whether the composite is deleted.
    pub fn is_deleted(&self) -> bool {
        self.deleted
    }

    /// The parts of the composite.
    pub fn slots(&self) -> &Slots<C> {
        &self.slots
    }

    /// The value.
    pub fn value(&self) -> &C::Value {
        &self.value
    }

    /// The ordered text of the whole (compare and hash only).
    pub fn text(&self) -> String {
        C::text(&self.value)
    }
}

/// Whether the declaration of `C` is at least as strict as EVERY slot, the optional ones too (marking, sight and AI ceiling): a
/// whole is never more open than a part it can hold, because a filled optional slot would show that part unmasked, to the wider
/// readers of the whole, or to an AI seat the part itself does not allow. A kind crate carries this as a golden row, next to one
/// `SlotRule::within` row per slot.
pub fn at_least_as_strict_as_its_slots<C: CompositeKind>() -> bool {
    let whole = declaration_of::<C>();
    C::SLOTS.iter().all(|slot| {
        C::MARKING >= slot.rule.marking
            && C::SIGHT.is_within(&slot.rule.sight)
            && whole.ai_ceiling <= slot.rule.ai_ceiling
    })
}
