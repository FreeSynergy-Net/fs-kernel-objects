//! The three column values of a measure field (`<name>_value`, `<name>_scale`, `<name>_unit`) and the one place that orders and compares
//! them.
//!
//! Pattern: Value Object over `fs_kernel_types::Measure` (a whole number in the smallest unit, its scale, the unit). With a scale per row,
//! `value` alone is NOT comparable (15 at scale 1 is 1.5, 125 at scale 2 is 1.25): every order, range or sum over the field goes through
//! [`Stored::to_scale`] / [`Stored::compare`], which bring both sides to a common scale and REFUSE what would overflow, never wrap.
//! `Stored::from_measure` normalises (1.50 and 1.5 store the same pair). Deviation: none.

use std::cmp::Ordering;

use fs_kernel_types::{Decimal, MathProblem, Measure, UnitRef};
use turso::Value;

use crate::v5::codec::{get_int, get_text, int, text};
use crate::v5::error::{Error, Result};

/// A measure as the three columns hold it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stored {
    /// The whole number in the smallest unit.
    pub value: i64,
    /// The decimal places (0 to 18).
    pub scale: u8,
    /// The canonical unit text (`ucum:g`, `iso4217:EUR`).
    pub unit: String,
}

fn bad(why: &str) -> Error {
    crate::v5::codec::invalid("measure", why)
}

impl Stored {
    /// The columns of a measure, normalised (no trailing zeros in the fraction).
    #[must_use]
    pub fn from_measure(m: &Measure) -> Self {
        let d = m.value.normalized();
        Self {
            value: d.mantissa(),
            scale: d.scale(),
            unit: m.unit.canonical(),
        }
    }

    /// The measure the columns hold.
    ///
    /// # Errors
    /// `Invalid` for a scale above 18 or a unit that is not a unit reference.
    pub fn to_measure(&self) -> Result<Measure> {
        let d = Decimal::new(self.value, self.scale).map_err(|_| bad("scale above 18"))?;
        let u = UnitRef::parse(&self.unit).map_err(|_| bad("not a unit"))?;
        Ok(Measure::new(d, u))
    }

    /// The three values to write, in column order (`_value`, `_scale`, `_unit`).
    #[must_use]
    pub fn values(&self) -> [Value; 3] {
        [
            int(self.value),
            int(i64::from(self.scale)),
            text(&self.unit),
        ]
    }

    /// Read the three values from `row` at `at`.
    ///
    /// # Errors
    /// `Invalid` for a damaged row.
    pub fn read(row: &[Value], at: usize) -> Result<Self> {
        Ok(Self {
            value: get_int(&row.to_vec(), at)?,
            scale: u8::try_from(get_int(&row.to_vec(), at + 1)?).map_err(|_| bad("scale"))?,
            unit: get_text(&row.to_vec(), at + 2)?,
        })
    }

    /// The value at the (larger or equal) scale `target`.
    ///
    /// # Errors
    /// `Invalid` when `target` is below the own scale or the result does not fit an `i64` (refused, never wrapped).
    pub fn to_scale(&self, target: u8) -> Result<i64> {
        let up = u32::from(
            target
                .checked_sub(self.scale)
                .ok_or_else(|| bad("a smaller scale"))?,
        );
        10_i64
            .checked_pow(up)
            .and_then(|f| self.value.checked_mul(f))
            .ok_or_else(|| bad(MathProblem::Overflow.code()))
    }

    /// Order two measures of the same unit.
    ///
    /// # Errors
    /// `Invalid` for different units, or when bringing them to a common scale overflows.
    pub fn compare(&self, other: &Self) -> Result<Ordering> {
        if self.unit != other.unit {
            return Err(bad(MathProblem::UnitMismatch.code()));
        }
        let common = self.scale.max(other.scale);
        Ok(self.to_scale(common)?.cmp(&other.to_scale(common)?))
    }
}

/// Sorts measures of one unit by their number (the only way to order a measure field: no query may `ORDER BY` or range-filter its
/// columns, because `value` alone does not order across scales).
///
/// # Errors
/// `Invalid` for different units or an overflow while bringing two to a common scale.
pub fn sorted(mut all: Vec<Stored>) -> Result<Vec<Stored>> {
    let mut failed = None;
    all.sort_by(|a, b| {
        a.compare(b).unwrap_or_else(|e| {
            failed.get_or_insert(e);
            Ordering::Equal
        })
    });
    failed.map_or(Ok(all), Err)
}
