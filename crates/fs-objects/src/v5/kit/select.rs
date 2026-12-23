//! Which columns a run of the column group walks: the fields up to a version, those appended in one version, the required ones, each expanded to
//! its columns (a measure is three).
//!
//! Pattern: Iterator over a kit in a `const` (`columns_of` counts, `locate` finds the field and the part of the n-th column). Deviation: none.

use fs_kernel_types::kit::Kit;

use super::storage::part_count;

/// Which fields a run walks.
#[derive(Clone, Copy)]
pub(super) enum Sel {
    /// Every field up to the version (the columns of the group).
    Upto,
    /// The fields appended in exactly this version (`ADD COLUMN`).
    Since,
    /// The fields the form requires, up to the version (the all-or-none rule).
    Required,
}

const fn picks(kit: &Kit, sel: Sel, upto: u16, i: usize) -> bool {
    let f = &kit.fields[i];
    match sel {
        Sel::Upto => f.since <= upto,
        Sel::Since => f.since == upto,
        Sel::Required => f.required && f.since <= upto,
    }
}

/// How many columns the picked fields make (a measure is three).
pub(super) const fn columns_of(kit: &Kit, sel: Sel, upto: u16) -> usize {
    let (mut i, mut n) = (0, 0);
    while i < kit.fields.len() {
        if picks(kit, sel, upto, i) {
            n += part_count(&kit.fields[i]);
        }
        i += 1;
    }
    n
}

/// Field and part of the `n`-th column of the picked fields.
pub(super) const fn locate(kit: &Kit, sel: Sel, upto: u16, n: usize) -> (usize, usize) {
    let (mut i, mut seen) = (0, 0);
    while i < kit.fields.len() {
        if picks(kit, sel, upto, i) {
            let w = part_count(&kit.fields[i]);
            if n < seen + w {
                return (i, n - seen);
            }
            seen += w;
        }
        i += 1;
    }
    panic!("the kit has fewer columns in this run")
}

/// Field number of the `n`-th measure field up to the version.
pub(super) const fn nth_measure(kit: &Kit, upto: u16, n: usize) -> usize {
    let (mut i, mut seen) = (0, 0);
    while i < kit.fields.len() {
        if kit.fields[i].since <= upto && part_count(&kit.fields[i]) > 1 {
            if seen == n {
                return i;
            }
            seen += 1;
        }
        i += 1;
    }
    panic!("the kit has fewer measure fields")
}

pub(super) const fn measures(kit: &Kit, upto: u16) -> usize {
    let (mut i, mut n) = (0, 0);
    while i < kit.fields.len() {
        if kit.fields[i].since <= upto && part_count(&kit.fields[i]) > 1 {
            n += 1;
        }
        i += 1;
    }
    n
}
