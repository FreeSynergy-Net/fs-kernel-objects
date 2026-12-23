//! The run-time oracle: does a table hold the column group of a kit exactly as the kit says?
//!
//! Pattern: Specification (a predicate with the reason for its "no") – used by the tests against the macros, and later
//! to lift the hand-written groups onto kits.

use fs_kernel_types::kit::Kit;

use super::group::Presence;
use super::storage::{part_count, part_of};
use crate::v5::spec::Table;

/// Why a table does not hold a kit group.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum GroupProblem {
    /// This column is not in the table.
    Missing(String),
    /// This column is in the table, but not at its place after the previous field.
    Order(String),
    /// This column has another column type than the kit says.
    Kind(String),
    /// This column has the wrong null rule for the presence.
    Null(String),
}

/// Check the group `prefix` of `kit` up to version `upto` in `table`.
///
/// # Errors
/// The first difference.
pub fn check_group(
    table: &Table,
    prefix: &str,
    kit: &Kit,
    upto: u16,
    presence: Presence,
) -> Result<(), GroupProblem> {
    let n = kit.count(upto);
    let name = |i: usize, part: usize| {
        format!(
            "{prefix}_{}{}",
            kit.fields[i].name,
            part_of(&kit.fields[i], part).0
        )
    };
    let first = name(0, 0);
    let start = table
        .cols
        .iter()
        .position(|c| c.name == first)
        .ok_or(GroupProblem::Missing(first))?;
    let mut at = start;
    for (i, f) in kit.fields.iter().enumerate().take(n) {
        for part in 0..part_count(f) {
            let want = name(i, part);
            let Some(col) = table.cols.get(at).filter(|c| c.name == want) else {
                return Err(if table.col(&want).is_some() {
                    GroupProblem::Order(want)
                } else {
                    GroupProblem::Missing(want)
                });
            };
            if col.logical != part_of(f, part).1 {
                return Err(GroupProblem::Kind(want));
            }
            let null = !(f.required && presence == Presence::Required);
            if col.null != null {
                return Err(GroupProblem::Null(want));
            }
            at += 1;
        }
    }
    Ok(())
}
