//! [`Kind`]: what a kind of object brings (its name, its version, its check); [`CheckToken`]: the seal on the check.
//!
//! Pattern: Template method with a sealed call — the kind implements [`Kind::check`], only the contract calls it.
//! The method takes a [`CheckToken`], a type that can be NAMED outside this crate but not BUILT (private field),
//! so no code outside `fs-object` can run a check by hand and nobody can skip it by building an object some other way.

use std::fmt;

use crate::{AiCeiling, Marking, Sight};

/// The proof that a check is run by the contract. Only [`crate::Object`] builds one.
///
/// A kind receives it in [`Kind::check`] and cannot make another; an outside crate cannot call `check` at all.
#[derive(Debug)]
pub struct CheckToken {
    _private: (),
}

impl CheckToken {
    /// Only the contract makes a token.
    pub(crate) fn new() -> Self {
        Self { _private: () }
    }
}

/// What a kind (a leaf or a composite) DECLARES about itself: name, version, marking, sight, AI ceiling, and which kinds it may hold. Only these six consts;
/// the defaults are fail closed (open marking, owner-only sight, no AI access). A [`Kind`] and a `CompositeKind` both extend
/// this trait, so nothing is declared twice and [`crate::declaration_of`] has one body.
pub trait Declared: 'static {
    /// The kind name as it goes on the wire, for example `email-address` (the crate is `fs-object-<name>`).
    const NAME: &'static str;
    /// The version of the kind. Accepting more is a minor; refusing what was accepted before is breaking.
    const VERSION: u32;
    /// How sensitive the value is. DECLARED here (compile time), ENFORCED by the contract: `Debug`, plans and errors
    /// mask a sensitive or secret value, and an object of a secret kind is refused until the vault path exists.
    const MARKING: Marking = Marking::Open;
    /// Who may see the value; the default is the owner only (fail closed). The door reads the compiled declaration only.
    const SIGHT: Sight = Sight::Owner;
    /// How far an AI seat may go; the default is no access. A ceiling the kind cannot raise at run time; for a sensitive or
    /// secret kind the effective ceiling is `None` whatever is declared (see `declaration_of`).
    const AI_CEILING: AiCeiling = AiCeiling::None;
    /// The names of the kinds this kind may CONTAIN (the "contained in" relation). FAIL CLOSED: the default is empty and an empty
    /// list lets nobody in; a kind becomes a container only by declaring a non-empty list. The contract refuses a child whose
    /// kind is not named here. The names are kind names (`Declared::NAME`), compared whole.
    const ACCEPTS: &'static [&'static str] = &[];
}

/// A kind of object: a name, a version, a parsed value, and the check that decides whether a value may exist.
///
/// The kind implements this trait. It brings no way to build, save or skip anything: the object is made by
/// [`crate::Object::make`], which runs [`Kind::check`] once at the edge (parse once, then trust).
pub trait Kind: Declared + Sized {
    /// The parsed, trusted value of the kind.
    type Value: Clone + fmt::Debug + PartialEq;
    /// Why a raw text is no value of this kind.
    type Problem: fmt::Debug + fmt::Display;

    /// The built-in condition of the kind: parse a raw text into a value, or say why not.
    ///
    /// Called only by the contract (the token cannot be built elsewhere). A check that cannot decide is a refusal.
    fn check(token: &CheckToken, raw: &str) -> Result<Self::Value, Self::Problem>;

    /// The canonical text of a value: what is stored and sent. `check(text(v))` must give `v` back.
    fn text(value: &Self::Value) -> String;
}
