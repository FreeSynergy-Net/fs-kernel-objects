//! The thirteen kinds, one constant each, and the ONE place that maps the enum to them.
//!
//! Pattern: Flyweight constants; the single `match` over the closed set `Logical` (§7a.2).

use super::judge as j;
use super::{Check, ColumnKind};
use crate::v5::spec::Logical;

const INT: ColumnKind = ColumnKind::new("INTEGER", "int", Check::None, j::integer);
const FREE_TEXT: ColumnKind = ColumnKind::new("TEXT", "free_text", Check::None, j::text);
const REAL: ColumnKind = ColumnKind::new("REAL", "real", Check::None, j::real);
const TEXT: ColumnKind = ColumnKind::new("TEXT", "text", Check::None, j::text);
const BOOL: ColumnKind = ColumnKind::new("INTEGER", "bool", Check::Flag, j::flag);
const UTC: ColumnKind = ColumnKind::new("INTEGER", "utc", Check::None, j::integer);
const LOCAL: ColumnKind = ColumnKind::new("INTEGER", "local", Check::None, j::local);
const DATE: ColumnKind = ColumnKind::new("INTEGER", "date", Check::None, j::date);
const ZONE: ColumnKind = ColumnKind::new("TEXT", "zone", Check::None, j::zone);
const BLOB: ColumnKind = ColumnKind::new("BLOB", "blob", Check::None, j::blob);
const REF: ColumnKind = ColumnKind::new("TEXT", "ref", Check::None, j::reference);
const IRI: ColumnKind = ColumnKind::new("TEXT", "iri", Check::None, j::iri);
const ENUM: ColumnKind = ColumnKind::new("TEXT", "enum", Check::Words, j::word);

/// The kind object of a logical type: the only place that decides by variant.
pub(in crate::v5) const fn kind_of(l: &Logical) -> &'static ColumnKind {
    match l {
        Logical::Int => &INT,
        Logical::FreeText => &FREE_TEXT,
        Logical::Real => &REAL,
        Logical::Text => &TEXT,
        Logical::Bool => &BOOL,
        Logical::Utc => &UTC,
        Logical::Local => &LOCAL,
        Logical::Date => &DATE,
        Logical::Zone => &ZONE,
        Logical::Blob => &BLOB,
        Logical::Ref => &REF,
        Logical::Iri => &IRI,
        Logical::Enum(_) => &ENUM,
    }
}
