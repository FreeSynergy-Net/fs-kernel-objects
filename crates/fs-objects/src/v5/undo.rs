//! OV5-7: undo, redo and revert through the log, with the rule "the object moved on since" (R10).
//!
//! Pattern: Command with an inverse (the log holds the before and after image of every field, so the inverse of an activity is its changes with
//! old and new swapped) + Strategy (`Apply`: the PROGRAM knows which table and column a field is; the store only checks the rule, bumps the
//! revision and logs). Redo is the undo of an undo: its activity holds the swapped changes, so swapping again restores them.
//! The rule: an activity may be undone only while the object is still at the revision that activity produced; any later write refuses with
//! `Changed { current }` (the person sees what happened since). A creation is not undone (it is taken back by delete); an activity without
//! a revision (an old row) cannot be checked and is refused. Deviation: none.

use fs_kernel_types::{ObjectId, PersonRef, Revision};

use super::codec::{get_id, get_int, get_text, id_value, invalid, text};
use super::conn::Conn;
use super::envelope::{self, state};
use super::error::{Error, Result};
use super::log::{FieldChange, Kind, changes_of, log_stamped};
use super::migrate::StepFuture;
use super::stamp::Stamp;
use super::store::Store;

/// Writes the inverse changes into the program's own tables: the changes given have `old` and `new` already swapped, so `new` is the value to
/// write (`None` = remove). It runs inside the unit of the undo.
pub type Apply = for<'a, 'c> fn(&'a Conn<'c>, ObjectId, &'a [FieldChange]) -> StepFuture<'a>;

fn swap(changes: Vec<FieldChange>) -> Vec<FieldChange> {
    changes
        .into_iter()
        .rev()
        .map(|c| FieldChange {
            old: c.new,
            new: c.old,
            ..c
        })
        .collect()
}

struct Row {
    id: String,
    object: ObjectId,
    kind: String,
    rev: Option<i64>,
    redacted: bool,
}

async fn row(c: &Conn<'_>, activity: &str) -> Result<Row> {
    let rows = c
        .query(
            "SELECT id, object, kind, rev, redacted FROM activity WHERE id = ?",
            vec![text(activity)],
        )
        .await?;
    let r = rows
        .first()
        .ok_or_else(|| invalid("activity", "there is no such activity"))?;
    Ok(Row {
        id: get_text(r, 0)?,
        object: get_id(r, 1)?,
        kind: get_text(r, 2)?,
        rev: super::codec::get_opt_int(r, 3)?,
        redacted: get_int(r, 4)? != 0,
    })
}

async fn current(c: &Conn<'_>, object: ObjectId) -> Result<Revision> {
    let s = state(c, object).await?.ok_or(Error::NotFound(object))?;
    Ok(Revision::read(s.rev))
}

/// One step: write the inverse of `a`, bump the revision, log an `Undo` that points at `a`.
async fn step(
    c: &Conn<'_>,
    a: &Row,
    expect: Revision,
    who: (&PersonRef, i64),
    stamp: &Stamp,
    apply: Apply,
) -> Result<Revision> {
    let inverse = swap(changes_of(c, &a.id).await?);
    apply(c, a.object, &inverse).await?;
    let after = envelope::bump(c, a.object, expect, None, who.1).await?;
    let stamp = Stamp {
        revision: Some(after),
        ..stamp.clone()
    };
    let id = log_stamped(c, a.object, Kind::Undo, who.0, who.1, &inverse, &stamp).await?;
    if let Some(id) = id {
        // the new activity points at the undone one; the undone one stays untouched
        c.exec(
            "UPDATE activity SET target = ? WHERE id = ?",
            vec![text(&a.id), text(&id)],
        )
        .await?;
    }
    Ok(after)
}

fn refuse_kind(a: &Row) -> Result<()> {
    if a.redacted {
        return Err(invalid(
            "activity",
            "a redacted activity has a partial before-image and cannot be undone",
        ));
    }
    if a.kind == Kind::Create.word() {
        return Err(invalid(
            "activity",
            "a creation is taken back by delete, not by undo",
        ));
    }
    Ok(())
}

/// Undoes (or redoes: pass the activity of an undo) one activity, if its object has not moved on since.
///
/// # Errors
/// `Changed { current }` when the object moved on; `Invalid` for a creation, an old activity without a revision or an unknown id; `NotFound`
/// for an object in the trash; the engine's error. Nothing is written in any of these cases.
pub async fn undo(
    store: &Store,
    activity: &str,
    who: &PersonRef,
    now: i64,
    stamp: &Stamp,
    apply: Apply,
) -> Result<Revision> {
    let c = store.begin().await?;
    let r = async {
        let a = row(&c, activity).await?;
        refuse_kind(&a)?;
        let at = a
            .rev
            .ok_or_else(|| invalid("activity.rev", "an old activity has no revision to check"))?;
        let now_rev = current(&c, a.object).await?;
        if i64::try_from(now_rev.number()).ok() != Some(at) {
            return Err(Error::Changed { current: now_rev });
        }
        step(&c, &a, now_rev, (who, now), stamp, apply).await
    }
    .await;
    let out = c.finish(r).await;
    if out.is_ok() {
        store.committed();
    }
    out
}

/// Takes an object back to the revision `to`: undoes, newest first, every activity that produced a later revision, in ONE unit. The chain must
/// be whole (each revision above `to` has exactly one activity) and end at the current revision, else `Changed`.
///
/// # Errors
/// As [`undo`]; `Invalid` when `to` is not below the current revision or the chain has a gap.
pub async fn revert(
    store: &Store,
    object: ObjectId,
    to: Revision,
    who: &PersonRef,
    now: i64,
    stamp: &Stamp,
    apply: Apply,
) -> Result<Revision> {
    let c = store.begin().await?;
    let r = async {
        let top = current(&c, object).await?;
        if to.number() >= top.number() {
            return Err(invalid("revision", "not below the current revision"));
        }
        let rows = c
            .query(
                "SELECT id FROM activity WHERE object = ? AND rev > ? AND kind <> 'Create' ORDER BY rev DESC, id DESC",
                vec![id_value(object), super::codec::int(i64::try_from(to.number()).unwrap_or(i64::MAX))],
            )
            .await?;
        let mut acts = Vec::new();
        for r in &rows {
            acts.push(row(&c, &get_text(r, 0)?).await?);
        }
        let want = top.number() - to.number();
        let whole = u64::try_from(acts.len()) == Ok(want)
            && acts.iter().zip(0..).all(|(a, i)| {
                a.rev == i64::try_from(top.number() - i).ok()
            });
        if !whole {
            return Err(Error::Changed { current: top });
        }
        for a in &acts {
            refuse_kind(a)?;
        }
        let mut at = top;
        for a in &acts {
            at = step(&c, a, at, (who, now), stamp, apply).await?;
        }
        Ok(at)
    }
    .await;
    let out = c.finish(r).await;
    if out.is_ok() {
        store.committed();
    }
    out
}

/// The object an activity belongs to and the revision it produced (for a caller that shows "undo" only while it can work).
///
/// # Errors
/// `Invalid` for an unknown id; the engine's error.
pub async fn undoable(c: &Conn<'_>, activity: &str) -> Result<bool> {
    let a = row(c, activity).await?;
    if a.kind == Kind::Create.word() || a.redacted {
        return Ok(false);
    }
    let Some(at) = a.rev else { return Ok(false) };
    Ok(state(c, a.object)
        .await?
        .is_some_and(|s| i64::try_from(s.rev) == Ok(at)))
}
