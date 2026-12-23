//! OV5-6: the change feed over `activity`: every unit of write in commit order, readable from a cursor, filtered by what the reader may see.
//!
//! Pattern: Iterator over a log with a resumable cursor (the cursor is the id of the last activity read) + Observer (`Store::subscribe`
//! wakes a reader after a commit). The ids are minted inside the write transaction and strictly rise (`log`), and writers are serialised
//! by `BEGIN IMMEDIATE`, and every id is minted strictly above the stored high-water mark (`meta.activity_high`, `id::new_id_above`), also after a
//! restart with the clock behind or from a second writer process, so the id order IS the commit order: a reader that resumes at any cursor sees every later activity exactly once.
//! The sight is the CURRENT owner of the object, applied to PAST activities too: after an ownership change the new owner reads the old before and
//! after values and the old owner loses them (stated here, decided with pair 1 on the delta row; a history with its own sight is a card). `Sight`
//! knows owners only: a kind whose sight comes from grants must not be read through `Sight::All` and a filter after the limit (host card). The rights
//! to read, undo or revert are the host's, not checked here.
//! The sight is part of the query and is applied BEFORE the limit and the cursor (no hidden row, no gap, no hidden count). Deviation: none.

use fs_kernel_types::{ObjectId, PersonRef};

use super::codec::{get_id, get_int, get_text, id_value, person_of, text};
use super::conn::Conn;
use super::error::Result;
use super::log::{FieldChange, changes_of};
use super::read::Sight;
use super::stamp::Stamp;

/// The most activities one page holds.
pub const MAX_PAGE: usize = 500;

/// Which activities to read besides the sight.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    /// Only this object.
    pub object: Option<ObjectId>,
    /// Only this kind word (`Create`, `Update`, ...).
    pub kind: Option<String>,
}

/// One activity with its stamp and its field changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// The activity id (the cursor).
    pub activity: String,
    /// The object it changed.
    pub object: ObjectId,
    /// The kind word.
    pub kind: String,
    /// Who acted.
    pub actor: PersonRef,
    /// When, milliseconds since the epoch.
    pub at: i64,
    /// Origin, command, run, step and the revision after the write.
    pub stamp: Stamp,
    /// The before and after of every changed field.
    pub changes: Vec<FieldChange>,
}

/// A page of the feed. `cursor` is where to resume: the id of the last activity in `items`, or the cursor that was given when there was none.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    /// The activities, oldest first.
    pub items: Vec<Change>,
    /// The resume point.
    pub cursor: Option<String>,
    /// Whether more activities follow right now.
    pub more: bool,
}

/// The activities after `since` (`None` = from the start) that `sight` and `filter` allow, oldest first, at most `limit`.
///
/// # Errors
/// The engine's error, or a damaged row.
pub async fn changes(
    c: &Conn<'_>,
    since: Option<&str>,
    filter: &Filter,
    sight: &Sight,
    limit: usize,
) -> Result<Page> {
    let n = limit.clamp(1, MAX_PAGE);
    let (seen, mut params) = sight.clause();
    let mut sql = format!(
        "SELECT a.id, a.object, a.kind, a.actor_id, a.actor_art, a.actor_abzug, a.at FROM activity a \
         JOIN objects o ON o.id = a.object WHERE 1 = 1{seen}"
    );
    if let Some(s) = since {
        sql.push_str(" AND a.id > ?");
        params.push(text(s));
    }
    if let Some(o) = filter.object {
        sql.push_str(" AND a.object = ?");
        params.push(id_value(o));
    }
    if let Some(k) = &filter.kind {
        sql.push_str(" AND a.kind = ?");
        params.push(text(k));
    }
    sql.push_str(" ORDER BY a.id LIMIT ?");
    params.push(turso::Value::Integer(
        i64::try_from(n + 1).unwrap_or(i64::MAX),
    ));
    let rows = c.query(&sql, params).await?;
    let more = rows.len() > n;
    let mut items = Vec::new();
    for r in rows.iter().take(n) {
        let activity = get_text(r, 0)?;
        items.push(Change {
            object: get_id(r, 1)?,
            kind: get_text(r, 2)?,
            actor: person_of(r, 3)?,
            at: get_int(r, 6)?,
            stamp: Stamp::of(c, &activity).await?,
            changes: changes_of(c, &activity).await?,
            activity,
        });
    }
    let cursor = items
        .last()
        .map(|i| i.activity.clone())
        .or_else(|| since.map(str::to_owned));
    Ok(Page {
        items,
        cursor,
        more,
    })
}
