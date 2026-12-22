//! R2: the checks on write for the logical column types (the engine checks only the storage class).
//!
//! Pattern: Strategy (one judgement per logical type, held by the kind object `column_kind::ColumnKind`); the column asks it for its
//! own value ([`Col::check`]) and adds the field name and the null rule; nothing here decides by kind.

use fs_kernel_types::Problem;
use turso::Value;

use super::codec::invalid;
use super::error::{Error, Result};
use super::spec::{Col, Table};

/// Check one value against its column. The error names `table.column`.
///
/// # Errors
/// `Invalid` when the value does not fit the logical type.
pub fn check_value(t: &Table, c: &Col, v: &Value) -> Result<()> {
    c.check(t, v)
}

impl Col {
    /// Check one value against this column of `t`. The error names `table.column`.
    ///
    /// # Errors
    /// `Invalid` when the value does not fit the logical type.
    pub fn check(&self, t: &Table, v: &Value) -> Result<()> {
        let field = format!("{}.{}", t.name, self.name);
        let bad = |why: &str| Err(invalid(&field, why));
        if matches!(v, Value::Null) {
            return if self.null {
                Ok(())
            } else {
                bad("must not be empty")
            };
        }
        self.logical
            .kind()
            .judge(&self.logical, v)
            .map_err(|why| invalid(&field, why.text()))
    }

    /// The problem of one value, if it has one.
    fn problem(&self, t: &Table, v: &Value) -> Option<Problem> {
        match self.check(t, v) {
            Err(Error::Invalid(mut p)) if !p.is_empty() => Some(p.remove(0)),
            _ => None,
        }
    }
}

/// Check a whole row (one value per column, in column order).
///
/// # Errors
/// `Invalid` with one problem for every value that does not fit, or when the number of values is wrong.
pub fn check_row(t: &Table, values: &[Value]) -> Result<()> {
    if values.len() != t.cols.len() {
        return Err(invalid(t.name, "wrong number of values"));
    }
    let all: Vec<Problem> = t
        .cols
        .iter()
        .zip(values)
        .filter_map(|(c, v)| c.problem(t, v))
        .collect();
    if all.is_empty() {
        Ok(())
    } else {
        Err(Error::Invalid(all))
    }
}
