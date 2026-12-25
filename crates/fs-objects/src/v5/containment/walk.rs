//! Reading the tree: the container of an object, whether a container holds anything, the chain above and the height below.
//!
//! Pattern: Transaction script (reads on the caller's connection).

use fs_kernel_types::ObjectId;

use super::super::codec::{damaged, get_id, get_opt_text, get_text, id_value, invalid, parse_id};
use super::super::conn::Conn;
use super::super::error::{Error, Result};

/// The most siblings or children one query takes at once (the `IN` list of a level walk).
const CHUNK: usize = 200;
/// The most objects the walk below one object visits (a subtree wider than this is refused: the cost of a move is bounded).
pub(super) const MOST_NODES: usize = 100_000;

/// The container of `child`, or `None` when it is at the top or not placed.
///
/// # Errors
/// The engine's error, or a damaged row.
pub async fn container_of(c: &Conn<'_>, child: ObjectId) -> Result<Option<ObjectId>> {
    let rows = c
        .query(
            "SELECT parent FROM object_containment WHERE child = ?",
            vec![id_value(child)],
        )
        .await?;
    match rows.first() {
        None => Ok(None),
        Some(r) => get_opt_text(r, 0)?
            .map(|t| parse_id(&t).ok_or_else(|| damaged("parent")))
            .transpose(),
    }
}

/// Whether the container still holds a LIVE object (one that is not in the trash).
///
/// # Errors
/// The engine's error.
pub async fn holds_live(c: &Conn<'_>, container: ObjectId) -> Result<bool> {
    let rows = c
        .query(
            "SELECT 1 FROM object_containment k JOIN objects o ON o.id = k.child \
             WHERE k.parent = ? AND o.deleted IS NULL LIMIT 1",
            vec![id_value(container)],
        )
        .await?;
    Ok(!rows.is_empty())
}

/// Whether any row still names the container (a trashed child counts).
///
/// # Errors
/// The engine's error.
pub async fn holds_any(c: &Conn<'_>, container: ObjectId) -> Result<bool> {
    let rows = c
        .query(
            "SELECT 1 FROM object_containment WHERE parent = ? LIMIT 1",
            vec![id_value(container)],
        )
        .await?;
    Ok(!rows.is_empty())
}

pub(super) async fn live_type(c: &Conn<'_>, id: ObjectId) -> Result<String> {
    let rows = c
        .query(
            "SELECT type FROM objects WHERE id = ? AND deleted IS NULL",
            vec![id_value(id)],
        )
        .await?;
    rows.first()
        .map_or(Err(Error::NotFound(id)), |r| get_text(r, 0))
}

/// How many levels the chain from `start` up to the top has (`start` counts as 1). Refuses a chain that meets `child` (a cycle) or
/// is longer than `cap` (a damaged or hostile chain cannot loop: the walk is bounded).
pub(super) async fn levels_above(
    c: &Conn<'_>,
    start: ObjectId,
    child: ObjectId,
    cap: usize,
) -> Result<usize> {
    let mut at = start;
    let mut levels = 0;
    loop {
        levels += 1;
        if at == child {
            return Err(invalid("containment.parent", "cycle"));
        }
        if levels > cap {
            return Err(invalid("containment.depth", "too-deep"));
        }
        match container_of(c, at).await? {
            Some(up) => at = up,
            None => return Ok(levels),
        }
    }
}

/// How many levels lie below `root` (an object without children: 0). Stops with `too-deep` past `levels_left` levels.
pub(super) async fn height_below(
    c: &Conn<'_>,
    root: ObjectId,
    levels_left: usize,
) -> Result<usize> {
    let mut level = vec![root];
    let mut height = 0;
    let mut seen = 1;
    loop {
        let mut next = Vec::new();
        for chunk in level.chunks(CHUNK) {
            let marks = vec!["?"; chunk.len()].join(",");
            let rows = c
                .query(
                    &format!("SELECT child FROM object_containment WHERE parent IN ({marks})"),
                    chunk.iter().map(|i| id_value(*i)).collect(),
                )
                .await?;
            for r in &rows {
                next.push(get_id(r, 0)?);
            }
            if seen + next.len() > MOST_NODES {
                return Err(invalid("containment.depth", "too-large"));
            }
        }
        if next.is_empty() {
            return Ok(height);
        }
        seen += next.len();
        if seen > MOST_NODES {
            return Err(invalid("containment.depth", "too-large"));
        }
        height += 1;
        if height > levels_left {
            return Err(invalid("containment.depth", "too-deep"));
        }
        level = next;
    }
}
