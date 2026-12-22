//! The logical column kinds as objects: what a kind IS (its storage class, its stored label, its table CHECK) and how it judges a value.
//!
//! Pattern: Strategy as a function value + Flyweight constants (§7a.2, logic lives in the object): one `ColumnKind` per logical type, ONE place maps the
//! enum to it (`Logical::kind`), and nothing else decides by kind. A new kind is one constant and one arm there; no other file changes.

mod judge;
mod kinds;
mod object;
mod why;

pub use object::{Check, ColumnKind};
pub use why::Why;

pub(super) use kinds::kind_of;
