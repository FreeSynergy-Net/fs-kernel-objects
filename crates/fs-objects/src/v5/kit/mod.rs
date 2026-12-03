//! Kits in the v5 tables: the column group, group rules and `ADD COLUMN` statements of an `fs-types` kit (ADR 0098).
//!
//! Pattern: Builder (compile-time) – the macros only wrap the `const fn`s of [`Spec`] so the text buffer is `'static`;
//! the list of fields lives once, in `fs_types::kit`. Files: `group.rs` builds, `text.rs` writes, `storage.rs` maps
//! the basic types, `check.rs` is the run-time oracle for the tests.

pub mod check;
pub mod group;
pub mod storage;
pub mod text;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_golden;

pub use check::{GroupProblem, check_group};
pub use group::{Gen, Presence, Spec, join};

/// `kit_cols!(pub NAME = KIT, "prefix", Presence::Required, upto)`: a `const NAME: [Col; N]` with the columns
/// `<prefix>_<field>` of every field of the kit up to the version `upto` (the pin of the table: it stays when the
/// kit grows). `N` comes from the kit, so a group cannot leave a field out.
#[macro_export]
macro_rules! kit_cols {
    ($vis:vis $name:ident = $kit:path, $prefix:literal, $presence:expr, $upto:expr) => {
        $vis const $name: [$crate::v5::spec::Col; $kit.count($upto)] = {
            const SPEC: $crate::v5::kit::Spec =
                $crate::v5::kit::Spec::new(&$kit, "", $prefix, $upto);
            const T: usize = SPEC.total($crate::v5::kit::Gen::Name);
            const B: [u8; T] = SPEC.fill::<T>($crate::v5::kit::Gen::Name);
            SPEC.cols::<{ $kit.count($upto) }>(&B, $presence)
        };
    };
}

/// `kit_checks!(pub NAME = KIT, "prefix", upto)`: the group rules of an optional group, a `const NAME: [&str; N]`
/// for `Table.constraints` ("all or none" of the required fields).
#[macro_export]
macro_rules! kit_checks {
    ($vis:vis $name:ident = $kit:path, $prefix:literal, $upto:expr) => {
        $vis const $name: [&'static str; $crate::v5::kit::Spec::new(&$kit, "", $prefix, $upto)
            .count($crate::v5::kit::Gen::Check)] = {
            const SPEC: $crate::v5::kit::Spec =
                $crate::v5::kit::Spec::new(&$kit, "", $prefix, $upto);
            const T: usize = SPEC.total($crate::v5::kit::Gen::Check);
            const B: [u8; T] = SPEC.fill::<T>($crate::v5::kit::Gen::Check);
            SPEC.texts::<{ SPEC.count($crate::v5::kit::Gen::Check) }>(
                $crate::v5::kit::Gen::Check,
                &B,
            )
        };
    };
}

/// `kit_add!(pub NAME = KIT, "table", "prefix", version)`: one `ALTER TABLE .. ADD COLUMN ..` for every field the
/// kit appended in `version`, a `const NAME: [&str; K]`; each goes into its own `Step::Sql`.
#[macro_export]
macro_rules! kit_add {
    ($vis:vis $name:ident = $kit:path, $table:literal, $prefix:literal, $version:expr) => {
        $vis const $name: [&'static str; $crate::v5::kit::Spec::new(&$kit, $table, $prefix, $version)
            .count($crate::v5::kit::Gen::Alter)] = {
            const SPEC: $crate::v5::kit::Spec =
                $crate::v5::kit::Spec::new(&$kit, $table, $prefix, $version);
            const T: usize = SPEC.total($crate::v5::kit::Gen::Alter);
            const B: [u8; T] = SPEC.fill::<T>($crate::v5::kit::Gen::Alter);
            SPEC.texts::<{ SPEC.count($crate::v5::kit::Gen::Alter) }>(
                $crate::v5::kit::Gen::Alter,
                &B,
            )
        };
    };
}
