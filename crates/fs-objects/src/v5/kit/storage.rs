//! The column type of every basic type a kit field can have: a table of data, not a `match`.
//!
//! Pattern: Table-driven (Replace Conditional with data) – a new basic type is a new line; a missing line is a panic
//! in the `const`, so the column group does not compile.

use fs_kernel_types::BasicType as B;
use fs_kernel_types::kit::KitField;

use crate::v5::spec::Logical;

/// Basic type to column type. A choice carries its words from the field; the empty list here is only the marker.
const TYPES: &[(B, Logical)] = &[
    (B::Reference, Logical::Iri),
    (B::ObjectId, Logical::Ref),
    (B::Choice, Logical::Enum(&[])),
    (B::LocalDateTime, Logical::Local),
    (B::Date, Logical::Date),
    (B::TimeZone, Logical::Zone),
    (B::Flag, Logical::Bool),
    (B::Integer, Logical::Int),
    (B::Whole, Logical::Int),
    (B::Text, Logical::Text),
    (B::DateTime, Logical::Utc),
];

/// The column type of a kit field.
///
/// # Panics
/// The basic type has no line in the table (in a `const`: a compile error).
#[must_use]
pub const fn logical(field: &KitField) -> Logical {
    let mut i = 0;
    while i < TYPES.len() {
        if TYPES[i].0 as u16 == field.basic as u16 {
            return match TYPES[i].1 {
                Logical::Enum(_) => Logical::Enum(field.choices),
                other => other,
            };
        }
        i += 1;
    }
    panic!("no column type for this basic type of a kit field: add a line to storage::TYPES")
}

/// The columns of a measure: a whole number in the smallest unit, its scale, and the unit (the shape of the kit `MEASURE`, ADR 0086 addendum).
const MEASURE_PARTS: [(&str, Logical); 3] = [
    ("_value", Logical::Int),
    ("_scale", Logical::Int),
    ("_unit", Logical::Text),
];

/// How many columns a kit field has: three for a measure, one for every other basic type.
#[must_use]
pub const fn part_count(field: &KitField) -> usize {
    if field.basic as u16 == B::Measure as u16 {
        MEASURE_PARTS.len()
    } else {
        1
    }
}

/// The name suffix and the column type of column `part` of a kit field (`("", type)` for a field of one column).
///
/// # Panics
/// `part` is not below [`part_count`], or the basic type has no line in the table (a compile error in a `const`).
#[must_use]
pub const fn part_of(field: &KitField, part: usize) -> (&'static str, Logical) {
    if field.basic as u16 == B::Measure as u16 {
        MEASURE_PARTS[part]
    } else {
        assert!(part == 0, "a field of one column has only part 0");
        ("", logical(field))
    }
}
