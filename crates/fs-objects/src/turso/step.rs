//! The one rule for a `(run, step)` that is already in the log, for `write_by` and `revert_by` alike.
//!
//! Pattern: Idempotent Receiver with Request Fingerprint (IETF idempotency-key draft §2.7) – the step key acts once, but
//! only for the SAME request of the SAME actor; the same key with another request is refused, never replayed.

use turso::{Connection, Value};

use super::codec::decode_activity;
use super::rows::opt_text;
use super::schema::ACTIVITY_COLS;
use super::sql::collect;
use crate::{Activity, By, Outcome, Recorded, Result};

/// What the log says to a `(run, step)`.
pub(super) enum StepState {
    /// Not in the log (or `by` has no step): write.
    Fresh,
    /// The same request of the same actor (or an old row without a fingerprint): the old unit, nothing is written.
    Repeat(Box<Recorded>),
    /// Another actor or another request: refuse.
    Reused(Box<Activity>),
}

/// Look `by.step` up and apply the rule. Another actor than the head of the old unit, or two fingerprints that differ,
/// is `Reused`; the same, or a side without a fingerprint (an old row, or a deprecated `By::step`), is a `Repeat`.
pub(super) async fn check_step(c: &Connection, by: &By) -> Result<StepState> {
    let (Some(context), Some(step)) = (&by.context, &by.step) else {
        return Ok(StepState::Fresh);
    };
    let rows = collect(
        c,
        &format!(
            "SELECT {ACTIVITY_COLS}, step_print FROM activities WHERE context = ? AND step = ? LIMIT 1"
        ),
        vec![Value::Text(context.clone()), Value::Text(step.clone())],
    )
    .await?;
    let Some(r) = rows.first() else {
        return Ok(StepState::Fresh);
    };
    let head = decode_activity(r)?;
    let old_print = opt_text(&r[18])?; // after the columns of `ACTIVITY_COLS` (command is 17)
    let differs = matches!((&old_print, &by.print), (Some(a), Some(b)) if a != b);
    if head.actor != by.actor || differs {
        return Ok(StepState::Reused(Box::new(head)));
    }
    let mut all = vec![head.clone()];
    let rest = collect(
        c,
        &format!("SELECT {ACTIVITY_COLS} FROM activities WHERE unit = ? ORDER BY id"),
        vec![Value::Text(head.id.to_string())],
    )
    .await?;
    for r in &rest {
        all.push(decode_activity(r)?);
    }
    Ok(StepState::Repeat(Box::new(Recorded {
        head,
        all,
        replayed: true,
    })))
}

impl StepState {
    /// The result that ends the call early, or `None` for a fresh step.
    pub(super) fn into_outcome(self) -> Option<Outcome> {
        match self {
            Self::Fresh => None,
            Self::Repeat(rec) => Some(Outcome::Done(*rec)),
            Self::Reused(by) => Some(Outcome::StepReused { by }),
        }
    }
}
