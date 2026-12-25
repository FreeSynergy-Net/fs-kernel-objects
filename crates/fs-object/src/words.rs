//! The record words: [`Word`], why a word is refused ([`Refused`], [`WordError`]) and what a word wants written ([`WritePlan`]).
//!
//! Pattern: none (plain data) — the words themselves are inherent methods of [`crate::Object`]; this module only names them.

use std::fmt;

use crate::SlotRow;
use crate::{Kind, Marking, ObjectId, Revision};

/// A record word: the one set of ways to change an object, written once for every kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Word {
    /// Make a new object.
    Create,
    /// Change the value of a live object.
    Change,
    /// Mark an object deleted (it can come back).
    Delete,
    /// Bring a deleted object back.
    Restore,
    /// Remove a deleted object for good.
    Purge,
}

/// Why a record word was refused for the state the object is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Refused {
    /// The object is deleted; only restore and purge apply.
    Deleted,
    /// The object is live; restore and purge apply to a deleted object only.
    NotDeleted,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Deleted => f.write_str("the object is deleted"),
            Self::NotDeleted => f.write_str("the object is not deleted"),
        }
    }
}

impl std::error::Error for Refused {}

/// The problem a check found, held so that a caller cannot print the payload of a masked (sensitive or secret) kind.
///
/// `Debug` and `Display` never show the payload of a masked kind (a check that echoes its raw input cannot leak through an
/// error), and [`Refusal::problem`] gives `None` for it.
pub struct Refusal<K: Kind>(K::Problem);

impl<K: Kind> Refusal<K> {
    pub(crate) fn new(problem: K::Problem) -> Self {
        Self(problem)
    }

    /// The problem of the check; `None` for a sensitive or secret kind (the payload may hold the value).
    pub fn problem(&self) -> Option<&K::Problem> {
        (!K::MARKING.is_masked()).then_some(&self.0)
    }

    /// The problem of the check by value; `None` for a sensitive or secret kind.
    pub fn into_problem(self) -> Option<K::Problem> {
        (!K::MARKING.is_masked()).then_some(self.0)
    }
}

impl<K: Kind> fmt::Debug for Refusal<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if K::MARKING.is_masked() {
            f.write_str(K::MARKING.mask())
        } else {
            fmt::Debug::fmt(&self.0, f)
        }
    }
}

impl<K: Kind> fmt::Display for Refusal<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if K::MARKING.is_masked() {
            write!(
                f,
                "the value is no value of the kind `{}` (masked)",
                K::NAME
            )
        } else {
            fmt::Display::fmt(&self.0, f)
        }
    }
}

/// Why a record word on an object failed: the state refuses it, the new value fails the check, or the kind is secret.
///
/// `Debug` and `Display` of a problem of a sensitive or secret kind are masked: a check that echoes its raw input
/// cannot leak the value through an error.
#[non_exhaustive]
pub enum WordError<K: Kind> {
    /// The state of the object refuses the word.
    State(Refused),
    /// The new value is no value of the kind.
    Problem(Refusal<K>),
    /// The kind is secret and the vault path does not exist yet; the raw text is dropped at once.
    SecretNeedsVault,
}

impl<K: Kind> fmt::Debug for WordError<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::State(why) => f.debug_tuple("State").field(why).finish(),
            Self::Problem(why) => f.debug_tuple("Problem").field(why).finish(),
            Self::SecretNeedsVault => f.write_str("SecretNeedsVault"),
        }
    }
}

impl<K: Kind> fmt::Display for WordError<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::State(why) => write!(f, "{why}"),
            Self::Problem(_) if K::MARKING.is_masked() => {
                write!(
                    f,
                    "the value is no value of the kind `{}` (masked)",
                    K::NAME
                )
            }
            Self::Problem(why) => write!(f, "{why}"),
            Self::SecretNeedsVault => write!(f, "secret-needs-vault: kind `{}`", K::NAME),
        }
    }
}

impl<K: Kind> std::error::Error for WordError<K> {}

/// Why an object could not be made or read back: the text fails the check, or the kind is secret.
///
/// Masked like [`WordError`] for sensitive and secret kinds.
#[non_exhaustive]
pub enum MakeError<K: Kind> {
    /// The text is no value of the kind.
    Problem(Refusal<K>),
    /// The kind is secret and the vault path does not exist yet; the raw text is dropped at once.
    SecretNeedsVault,
}

impl<K: Kind> fmt::Debug for MakeError<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Problem(why) => f.debug_tuple("Problem").field(why).finish(),
            Self::SecretNeedsVault => f.write_str("SecretNeedsVault"),
        }
    }
}

impl<K: Kind> fmt::Display for MakeError<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Problem(_) if K::MARKING.is_masked() => {
                write!(
                    f,
                    "the value is no value of the kind `{}` (masked)",
                    K::NAME
                )
            }
            Self::Problem(why) => write!(f, "{why}"),
            Self::SecretNeedsVault => write!(f, "secret-needs-vault: kind `{}`", K::NAME),
        }
    }
}

impl<K: Kind> std::error::Error for MakeError<K> {}

/// What a record word wants written: nothing is written by the word itself.
///
/// The store takes a plan only together with the proof of the guard step (a later step of the contract).
#[derive(Clone, PartialEq, Eq)]
pub struct WritePlan {
    word: Word,
    target: ObjectId,
    revision: Revision,
    text: Option<String>,
    rows: Vec<SlotRow>,
    marking: Marking,
}

impl fmt::Debug for WritePlan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match (&self.text, self.marking.is_masked()) {
            (Some(_), true) => Some(self.marking.mask()),
            (Some(text), false) => Some(text.as_str()),
            (None, _) => None,
        };
        f.debug_struct("WritePlan")
            .field("word", &self.word)
            .field("target", &self.target)
            .field("revision", &self.revision)
            .field("text", &text)
            .field("slot_rows", &self.rows.len())
            .finish()
    }
}

impl WritePlan {
    pub(crate) fn new(
        word: Word,
        target: ObjectId,
        revision: Revision,
        text: Option<String>,
        marking: Marking,
    ) -> Self {
        Self {
            word,
            target,
            revision,
            text,
            rows: Vec::new(),
            marking,
        }
    }

    /// The same plan for a composite: it also carries the slot rows to store.
    pub(crate) fn with_rows(mut self, rows: Vec<SlotRow>) -> Self {
        self.rows = rows;
        self
    }

    /// The slot rows to store for a composite (`Create`, `Change`, `Restore`); empty for a leaf object and for `Delete` and `Purge`.
    /// A sensitive composite hands them to the door like its text: masked, never to an AI seat.
    pub fn rows(&self) -> &[SlotRow] {
        &self.rows
    }

    /// How sensitive the text of the plan is: the door masks a sensitive text and never hands it to an AI seat.
    pub fn marking(&self) -> Marking {
        self.marking
    }

    /// The record word.
    pub fn word(&self) -> Word {
        self.word
    }
    /// The object the plan is about.
    pub fn target(&self) -> ObjectId {
        self.target
    }
    /// The revision the object has after the plan is written.
    pub fn revision(&self) -> Revision {
        self.revision
    }
    /// The canonical text to store (`Create`, `Change`, `Restore`); `None` for `Delete` and `Purge`.
    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }
}
