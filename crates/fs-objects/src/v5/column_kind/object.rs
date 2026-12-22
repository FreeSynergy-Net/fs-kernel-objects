//! The kind object: data plus one behaviour.
//!
//! Pattern: Strategy as a function value (the judgement) + Flyweight data (storage class, label, `CHECK`).

use turso::Value;

use super::Why;
use crate::v5::spec::Logical;

/// Which table `CHECK` a kind adds to its column definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Check {
    /// None: the storage class says enough.
    None,
    /// `IN (0,1)`.
    Flag,
    /// `IN ('a','b')`: the words the column carries (`Logical::Enum`).
    Words,
}

/// One logical column kind: data plus one behaviour.
pub struct ColumnKind {
    sql: &'static str,
    label: &'static str,
    check: Check,
    judge: fn(&Logical, &Value) -> Result<(), Why>,
}

impl ColumnKind {
    pub(super) const fn new(
        sql: &'static str,
        label: &'static str,
        check: Check,
        judge: fn(&Logical, &Value) -> Result<(), Why>,
    ) -> Self {
        Self {
            sql,
            label,
            check,
            judge,
        }
    }

    /// The engine storage class (`INTEGER`, `REAL`, `TEXT`, `BLOB`).
    #[must_use]
    pub const fn sql(&self) -> &'static str {
        self.sql
    }

    /// The name stored in `fs_column.logical`.
    #[must_use]
    pub const fn label(&self) -> &'static str {
        self.label
    }

    /// The table `CHECK` the kind adds.
    #[must_use]
    pub const fn check(&self) -> Check {
        self.check
    }

    /// Judge one value that is not null (the null rule is the column's). `logical` is the column's own kind, for the words an `Enum` carries.
    ///
    /// # Errors
    /// [`Why`] the value does not fit.
    pub fn judge(&self, logical: &Logical, value: &Value) -> Result<(), Why> {
        (self.judge)(logical, value)
    }
}
