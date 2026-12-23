//! Kits in the v5 tables: the column group, group rules and `ADD COLUMN` statements of an `fs-kernel-types` kit (ADR 0098).
//!
//! Pattern: Builder (compile-time) – the macros only wrap the `const fn`s of [`Spec`] so the text buffer is `'static`;
//! the list of fields lives once, in `fs_kernel_types::kit`. Files: `group.rs` builds, `text.rs` writes, `storage.rs` maps
//! the basic types, `check.rs` is the run-time oracle for the tests.

pub mod check;
pub mod group;
pub mod macros;
pub mod measure;
mod select;
pub mod storage;
pub mod text;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_golden;
#[cfg(test)]
mod tests_measure;

pub use check::{GroupProblem, check_group};
pub use group::{Gen, Presence, Spec, join};
