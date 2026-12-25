//! What a kind DECLARES at compile time beyond its marking: who sees it ([`Sight`]), how far an AI may go ([`AiCeiling`]), and
//! for a slot of a composite which fields may be shared ([`Share`], [`SlotRule`]).
//!
//! Pattern: Declaration (consts of the kind) + golden row — nothing here changes at run time. The DOOR (guard step) reads the
//! compiled declaration only and decides; an unknown role name means nobody beyond the owner (fail closed). A weakening is a
//! breaking change of the kind: one golden declaration row per kind turns red and forces the `VERSION` step in the same head.

use crate::{Declared, Marking};

/// The name of a role the door resolves (for example `family`). Opaque to this crate: no group semantics here.
///
/// Built only by [`RoleName::new`], a `const fn` that refuses a bad spelling at compile time (lower-case letters, digits and
/// `-`; starts with a letter; at most 64 bytes), so a typo cannot compile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RoleName(&'static str);

impl RoleName {
    /// The role name; a bad spelling is a compile error when used in a `const`.
    ///
    /// # Panics
    /// At compile time (in a `const`), when the name is empty, longer than 64 bytes, does not start with a lower-case
    /// letter, or holds a byte other than a lower-case letter, a digit or `-`.
    pub const fn new(name: &'static str) -> Self {
        let bytes = name.as_bytes();
        assert!(
            !bytes.is_empty() && bytes.len() <= 64,
            "a role name has 1 to 64 bytes"
        );
        assert!(
            bytes[0].is_ascii_lowercase(),
            "a role name starts with a lower-case letter"
        );
        let mut index = 0;
        while index < bytes.len() {
            let byte = bytes[index];
            assert!(
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-',
                "a role name holds lower-case letters, digits and `-`"
            );
            index += 1;
        }
        Self(name)
    }

    /// The name.
    pub const fn as_str(&self) -> &'static str {
        self.0
    }
}

/// Who may see the value. The default of a kind is the owner only (fail closed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Sight {
    /// The owner only.
    Owner,
    /// The owner and the people of these roles; the door resolves the names, an unknown name matches nobody.
    Named(&'static [RoleName]),
    /// Everybody who may see the module's data at all: the widest sight, for plain vocabulary kinds (a currency, a date).
    /// It is declared, never listed: a list of "all roles" would go stale with every new role.
    Everyone,
}

impl Sight {
    /// Whether this sight is equal to or narrower than `wider` (every reader of this one is a reader of the other).
    pub fn is_within(&self, wider: &Self) -> bool {
        match (self, wider) {
            (Self::Owner, _) | (_, Self::Everyone) => true,
            (Self::Named(_), Self::Owner) | (Self::Everyone, _) => false,
            (Self::Named(mine), Self::Named(theirs)) => {
                mine.iter().all(|role| theirs.contains(role))
            }
        }
    }
}

/// How far an AI seat may go with the kind: a ceiling the kind cannot raise for itself; the guard enforces it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum AiCeiling {
    /// No access.
    None,
    /// Read only.
    Read,
    /// Read and write.
    ReadWrite,
}

/// Whether a slot of a composite MAY be shared. This is eligibility, declared at compile time; the person's actual choice per
/// field is data in the record that the door reads, never a const.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Share {
    /// The slot is never shared.
    Never,
    /// The slot may be shared if the person chooses so.
    Eligible,
}

/// The declaration of one kind, as the door reads it: the golden row of a kind compares it with its expected value.
///
/// `#[non_exhaustive]` with readable fields: a later field never breaks a golden row, because the row builds the expected value with
/// [`Declaration::new`] (and [`Declaration::with_accepts`]). RULE: every later field has a fail-closed default, so adding one is additive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Declaration {
    /// How sensitive the value is.
    pub marking: Marking,
    /// Who may see it.
    pub sight: Sight,
    /// How far an AI seat may go.
    pub ai_ceiling: AiCeiling,
    /// The kind names it may contain; empty = a container of nothing (fail closed).
    pub accepts: &'static [&'static str],
}

impl Declaration {
    /// The declaration of a kind that holds nothing: `accepts` is empty (fail closed).
    pub const fn new(marking: Marking, sight: Sight, ai_ceiling: AiCeiling) -> Self {
        Self {
            marking,
            sight,
            ai_ceiling,
            accepts: &[],
        }
    }

    /// The same declaration of a container, naming the kinds it may hold.
    #[must_use]
    pub const fn with_accepts(mut self, accepts: &'static [&'static str]) -> Self {
        self.accepts = accepts;
        self
    }
}

/// The declaration of kind `K`. The AI ceiling of a sensitive or secret kind is `None` here, whatever the kind declares: a
/// masked value is never handed to an AI seat.
pub fn declaration_of<K: Declared>() -> Declaration {
    Declaration {
        marking: K::MARKING,
        sight: K::SIGHT,
        ai_ceiling: if K::MARKING.is_masked() {
            AiCeiling::None
        } else {
            K::AI_CEILING
        },
        accepts: K::ACCEPTS,
    }
}

/// The rule of one slot of a composite kind: never weaker than the leaf kind in the slot, and the share eligibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotRule {
    /// The marking of the slot (at least that of the leaf kind).
    pub marking: Marking,
    /// Who may see the slot (equal to or narrower than the leaf kind's sight).
    pub sight: Sight,
    /// How far an AI seat may go with the slot (never wider than the leaf kind's effective ceiling).
    pub ai_ceiling: AiCeiling,
    /// Whether the slot may be shared.
    pub share: Share,
}

/// Why a slot rule is weaker than the leaf kind in the slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Widens {
    /// The slot marking is weaker than the leaf kind's.
    Marking,
    /// The slot sight is wider than the leaf kind's.
    Sight,
    /// The slot AI ceiling is wider than the leaf kind's effective ceiling.
    AiCeiling,
}

impl SlotRule {
    /// Whether the slot is equal to or stricter than the leaf kind `K`; the strictest of slot and leaf wins.
    pub fn within<K: Declared>(&self) -> Result<(), Widens> {
        let leaf = declaration_of::<K>();
        if self.marking < leaf.marking {
            return Err(Widens::Marking);
        }
        if !self.sight.is_within(&leaf.sight) {
            return Err(Widens::Sight);
        }
        if self.ai_ceiling > leaf.ai_ceiling {
            return Err(Widens::AiCeiling);
        }
        Ok(())
    }
}
