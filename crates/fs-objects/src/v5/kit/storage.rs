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
