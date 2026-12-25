//! [`Marking`]: how sensitive the value of a kind is. A kind DECLARES it (a const); the contract ENFORCES it.
//!
//! Pattern: Declaration + enforcement — the kind says what it is at compile time (`Kind::MARKING`), nothing can change it
//! at run time, and the contract does the masking and the refusals, so no kind has to remember them.

/// How sensitive the value of a kind is (the three levels of the standard state words: open, sensitive, secret).
///
/// 1. [`Marking::Open`]: no mask.
/// 2. [`Marking::Sensitive`]: shown only to the owner and the people allowed, masked by default, never handed to an AI seat.
///    LIMIT: `Object::text` and `Object::value` stay usable inside the process; the protection is the door's (the guard step at
///    the process edge), and `Debug`, the write plan and the errors of the contract mask the value here.
/// 3. [`Marking::Secret`]: never shown, never carried as a plain argument, kept in the vault. Until the vault path exists an
///    object of a secret kind is REFUSED loudly (`secret-needs-vault`), never dropped silently.
///
/// Weakening a declaration (secret to sensitive to open) is a breaking change of the kind: change its `VERSION` in the same
/// head; a golden declaration row per kind turns red otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Marking {
    /// No mask.
    Open,
    /// Masked by default; shown only to the owner and the people allowed.
    Sensitive,
    /// Never shown, never a plain argument; kept in the vault.
    Secret,
}

impl Marking {
    /// The stricter of two markings (a slot of a composite is never weaker than its leaf kind).
    #[must_use]
    pub fn strictest(self, other: Self) -> Self {
        self.max(other)
    }

    /// Whether the value must not appear in `Debug` output, plans and errors.
    pub fn is_masked(self) -> bool {
        self != Self::Open
    }

    /// The word printed instead of a masked value.
    pub fn mask(self) -> &'static str {
        match self {
            Self::Open => "",
            Self::Sensitive => "<sensitive>",
            Self::Secret => "<secret>",
        }
    }
}
