//! [`CompositeKind`]: a kind made of slots (each slot holds objects of a leaf kind); [`Composite`]: its object.
//!
//! Pattern: Smart constructor + sealed Template method, as for a leaf kind. A composite has no raw text: its parts are
//! objects that already passed their own check, put into [`Slots`] (a slot takes an `Object<Leaf>`, never a text), and
//! [`Composite::make_from_slots`] runs the sealed [`CompositeKind::check_slots`] once. There is no other way to make one.

use std::fmt;
use std::marker::PhantomData;

use crate::kind::{CheckToken, Declared, Kind};
use crate::{Marking, Object, ObjectId, Revision, SlotRule, declaration_of};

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
    /// The parsed, trusted value of the whole.
    type Value: Clone + fmt::Debug + PartialEq;
    /// Why the slots are no value of this kind.
    type Problem: fmt::Debug + fmt::Display;

    /// The cross-slot rules ("a name or one contact is given"). Called only by the contract (the token cannot be built elsewhere).
    fn check_slots(token: &CheckToken, slots: &Slots<Self>) -> Result<Self::Value, Self::Problem>;

    /// The ordered text of the whole: for compare and hash only, never parsed back.
    fn text(value: &Self::Value) -> String;
}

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
}

impl fmt::Display for SlotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(slot) => write!(f, "no slot `{slot}`"),
            Self::WrongKind { slot, expected } => write!(f, "slot `{slot}` holds `{expected}`"),
            Self::NotMultiple(slot) => write!(f, "slot `{slot}` holds one value"),
        }
    }
}

impl std::error::Error for SlotError {}

/// The parts of a composite: the canonical texts of leaf objects, by slot. Debug shows names and counts, never a value.
pub struct Slots<C: CompositeKind> {
    parts: Vec<(&'static str, Vec<String>)>,
    kind: PhantomData<C>,
}

impl<C: CompositeKind> Default for Slots<C> {
    fn default() -> Self {
        Self {
            parts: Vec::new(),
            kind: PhantomData,
        }
    }
}

impl<C: CompositeKind> fmt::Debug for Slots<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut shown = f.debug_map();
        for (slot, texts) in &self.parts {
            shown.entry(slot, &texts.len());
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
        let at = self.parts.iter().position(|(name, _)| *name == slot);
        match at {
            Some(i) if !spec.multiple => {
                let _ = i;
                return Err(SlotError::NotMultiple(spec.name));
            }
            Some(i) => self.parts[i].1.push(part.text()),
            None => self.parts.push((spec.name, vec![part.text()])),
        }
        Ok(self)
    }

    /// The texts in `slot`, in the order they were put (for the check of the composite).
    pub fn texts(&self, slot: &str) -> &[String] {
        self.parts
            .iter()
            .find(|(name, _)| *name == slot)
            .map_or(&[], |(_, texts)| texts.as_slice())
    }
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
    id: ObjectId,
    revision: Revision,
    value: C::Value,
}

impl<C: CompositeKind> fmt::Debug for Composite<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut shown = f.debug_struct("Composite");
        shown
            .field("kind", &C::NAME)
            .field("id", &self.id)
            .field("revision", &self.revision);
        if C::MARKING.is_masked() {
            shown.field("value", &C::MARKING.mask());
        } else {
            shown.field("value", &self.value);
        }
        shown.finish()
    }
}

impl<C: CompositeKind> Composite<C> {
    /// Make a composite from its slots: every required slot is there, then the sealed check of the kind runs once.
    pub fn make_from_slots(slots: &Slots<C>) -> Result<Self, CompositeError<C>> {
        if C::MARKING == Marking::Secret {
            return Err(CompositeError::SecretNeedsVault);
        }
        for spec in C::SLOTS.iter().filter(|s| s.required) {
            if slots.texts(spec.name).is_empty() {
                return Err(CompositeError::Missing(spec.name));
            }
        }
        let value = C::check_slots(&CheckToken::new(), slots)
            .map_err(|why| CompositeError::Problem(Held(why)))?;
        Ok(Self {
            id: ObjectId::new(),
            revision: Revision::first(),
            value,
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
