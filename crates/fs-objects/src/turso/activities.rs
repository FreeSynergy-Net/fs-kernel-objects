//! Activity-log rows: load, insert, and the compact step view used by undo.
//!
//! Pattern: Repository (internal) — the only module that knows the `activities` table layout.

use fs_kernel_types::BasicValue as _;
use turso::{Connection, Value};

use super::codec::decode_activity;
use super::rows::{int, opt_text, text};
use super::schema::ACTIVITY_COLS;
use super::sql::{collect, exec};
use crate::history::Step;
use crate::{Activity, ActivityId, Error, Result, art_word};

/// Load one activity by id.
pub(super) async fn load_activity(c: &Connection, id: ActivityId) -> Result<Option<Activity>> {
    let rows = collect(
        c,
        &format!("SELECT {ACTIVITY_COLS} FROM activities WHERE id = ?"),
        vec![Value::Text(id.to_string())],
    )
    .await?;
    rows.first().map(|r| decode_activity(r)).transpose()
}

/// Append an activity row. `print` = the fingerprint of the request behind the step (only the head of a unit has one).
///
/// The row takes the next number of its owner's log (`owner_seq`, from the per-owner high-water counter, raised here in the
/// transaction of the insert and never lowered, so a number is never used twice, not even after rows were erased). A row without
/// an owner is refused: from schema 8 on every activity belongs to a person.
pub(super) async fn insert_activity(
    c: &Connection,
    a: &Activity,
    print: Option<&str>,
) -> Result<()> {
    let Some(owner) = a.owner.as_ref() else {
        return Err(Error::Invalid(
            "an activity needs an owner (the store has none)".into(),
        ));
    };
    let (owner_id, owner_art) = (owner.id.canonical(), art_word(owner.art)?);
    let seq = take_owner_seq(c, &owner_id, owner_art).await?;
    exec(
        c,
        &format!(
            "INSERT INTO activities ({ACTIVITY_COLS}, step_print, owner_seq) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)"
        ),
        vec![
            Value::Text(a.id.to_string()),
            Value::Text(a.kind.as_str().into()),
            Value::Text(a.object.to_string()),
            Value::Text(a.actor.clone()),
            Value::Integer(a.at.timestamp_micros()),
            a.target.map_or(Value::Null, |t| Value::Text(t.to_string())),
            Value::Text(a.payload.to_string()),
            Value::Integer(i64::from(a.synced)),
            Value::Text(
                a.owner
                    .as_ref()
                    .map_or_else(String::new, |p| p.id.canonical()),
            ),
            Value::Text(
                a.owner
                    .as_ref()
                    .map(|p| art_word(p.art))
                    .transpose()?
                    .unwrap_or_default()
                    .into(),
            ),
            Value::Text(a.origin.program().unwrap_or_default().to_owned()),
            Value::Text(a.origin.instance().unwrap_or_default().to_owned()),
            Value::Text(a.origin.device().unwrap_or_default().to_owned()),
            a.context.clone().map_or(Value::Null, Value::Text),
            a.step.clone().map_or(Value::Null, Value::Text),
            a.unit.map_or(Value::Null, |u| Value::Text(u.to_string())),
            Value::Integer(a.revision as i64),
            a.command.clone().map_or(Value::Null, Value::Text),
            print.map_or(Value::Null, |p| Value::Text(p.into())),
            Value::Integer(seq),
        ],
    )
    .await?;
    Ok(())
}

/// The next number of one owner's log: the high-water counter plus one, written back at once (the caller holds the writer
/// transaction). The unique index on `(owner_id, owner_art, owner_seq)` refuses a duplicate even if that ever failed.
async fn take_owner_seq(c: &Connection, owner_id: &str, owner_art: &str) -> Result<i64> {
    let keys = || vec![Value::Text(owner_id.into()), Value::Text(owner_art.into())];
    let rows = collect(
        c,
        "SELECT high FROM activity_counters WHERE owner_id = ? AND owner_art = ?",
        keys(),
    )
    .await?;
    if let Some(r) = rows.first() {
        let next = int(&r[0])? + 1;
        let mut args = vec![Value::Integer(next)];
        args.extend(keys());
        exec(
            c,
            "UPDATE activity_counters SET high = ? WHERE owner_id = ? AND owner_art = ?",
            args,
        )
        .await?;
        return Ok(next);
    }
    let mut args = keys();
    args.push(Value::Integer(1));
    exec(
        c,
        "INSERT INTO activity_counters (owner_id, owner_art, high) VALUES (?, ?, ?)",
        args,
    )
    .await?;
    Ok(1)
}

/// The state-changing steps of one actor in log order (input of `history::compute`).
pub(super) async fn load_steps(c: &Connection, actor: &str) -> Result<Vec<Step>> {
    let rows = collect(
        c,
        "SELECT id, kind, target, redacted FROM activities \
         WHERE actor = ? AND kind IN ('Create','Update','Delete','Undo') ORDER BY id",
        vec![Value::Text(actor.into())],
    )
    .await?;
    rows.iter()
        .map(|r| {
            Ok(Step {
                id: text(&r[0])?.parse()?,
                kind: text(&r[1])?.parse()?,
                target: opt_text(&r[2])?.map(|s| s.parse()).transpose()?,
                redacted: int(&r[3])? != 0,
            })
        })
        .collect()
}

/// Highest activity id ever handed out: the log's maximum or the remembered high-water mark, whichever
/// is higher (purge and compaction can remove the newest entry; the hub has already accepted its id).
pub(super) async fn last_activity_id(c: &Connection) -> Result<Option<ActivityId>> {
    let mut best: Option<ActivityId> = None;
    for sql in [
        "SELECT MAX(id) FROM activities",
        "SELECT value FROM meta WHERE key = 'activity_high'",
    ] {
        let rows = collect(c, sql, vec![]).await?;
        if let Some(Value::Text(s)) = rows.first().and_then(|r| r.first()) {
            let id: ActivityId = s.parse()?;
            best = best.max(Some(id));
        }
    }
    Ok(best)
}

/// Remember the current highest activity id before entries are removed, so a reopen cannot hand it out again.
pub(super) async fn remember_high_water(c: &Connection) -> Result<()> {
    if let Some(h) = last_activity_id(c).await? {
        exec(c, "DELETE FROM meta WHERE key = 'activity_high'", vec![]).await?;
        exec(
            c,
            "INSERT INTO meta (key, value) VALUES ('activity_high', ?)",
            vec![Value::Text(h.to_string())],
        )
        .await?;
    }
    Ok(())
}

/// Before compaction removes log rows: remember the highest revision of every object that no longer exists (meta key
/// `rev:<id>`), so [`last_revision`] still knows it when the id is written again (no ABA after compaction).
pub(super) async fn remember_revisions(c: &Connection) -> Result<()> {
    exec(
        c,
        "INSERT OR REPLACE INTO meta (key, value) \
         SELECT 'rev:' || object_id, CAST(MAX(revision) AS TEXT) FROM activities \
         WHERE revision > 0 AND object_id NOT IN (SELECT id FROM objects) GROUP BY object_id",
        vec![],
    )
    .await?;
    Ok(())
}

/// Mark an inserted activity as written without images (see `purge`).
pub(super) async fn mark_redacted(c: &Connection, id: ActivityId) -> Result<()> {
    exec(
        c,
        "UPDATE activities SET redacted = 1 WHERE id = ?",
        vec![Value::Text(id.to_string())],
    )
    .await?;
    Ok(())
}

/// The highest revision the log ever recorded for `object` (0 if none): a recreated object continues from here, so
/// an old `expect` can never match a later incarnation (no ABA).
pub(super) async fn last_revision(c: &Connection, object: crate::ObjectId) -> Result<u64> {
    let rows = collect(
        c,
        "SELECT COALESCE(MAX(revision), 0) FROM activities WHERE object_id = ?",
        vec![Value::Text(object.to_string())],
    )
    .await?;
    let logged = match rows.first() {
        Some(r) => int(&r[0])? as u64,
        None => 0,
    };
    let marks = collect(
        c,
        "SELECT value FROM meta WHERE key = ?",
        vec![Value::Text(format!("rev:{object}"))],
    )
    .await?;
    let marked = marks
        .first()
        .and_then(|r| text(&r[0]).ok())
        .and_then(|t| t.parse::<u64>().ok())
        .unwrap_or(0);
    Ok(logged.max(marked))
}
