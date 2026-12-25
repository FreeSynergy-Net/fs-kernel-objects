//! The writer and the listing of "contained in": `contain` (the checks and the one-row write) and `children`.
//!
//! Pattern: Transaction script (in the caller's transaction).

use fracindex::Fracindex;
use fs_kernel_types::{ObjectId, PersonRef};
use turso::Value;

use super::super::codec::{id_value, invalid, text};
use super::super::conn::Conn;
use super::super::error::{Error, Result};
use super::super::log::{FieldChange, Kind, log};
use super::super::log_codec::LogValue;
use super::super::tables_more::OBJECT_CONTAINMENT;
use super::limits::{Limits, Moved, Placing, Position};
use super::order::{key_for, siblings_of};
use super::walk::{container_of, height_below, levels_above, live_type};

/// A missing or trashed object answers like a missing right; an engine error stays an engine error.
fn missing_is_denied(e: Error) -> Error {
    match e {
        Error::NotFound(_) => denied(),
        other => other,
    }
}

fn denied() -> Error {
    invalid("containment", "not-allowed")
}

/// Put `child` into `parent` (`None`: at the top) at `at`. One transaction's work: the caller finishes it.
///
/// # Errors
/// `Invalid` with the reason `not-allowed` (a missing right, or the child or the container is missing or in the trash: one answer),
/// `kind-not-accepted`, `cycle`, `too-deep`, `unknown-sibling` or `key-too-long`, or the engine's error.
#[allow(clippy::too_many_arguments)]
pub async fn contain(
    c: &Conn<'_>,
    host: &dyn Placing,
    limits: &Limits,
    actor: &PersonRef,
    now: i64,
    child: ObjectId,
    parent: Option<ObjectId>,
    at: Position,
) -> Result<Moved> {
    // The rights come FIRST and "no right" and "not there" give the ONE same answer, so an id is no way to find out whether an
    // object exists, is in the trash or is hidden.
    if !host.may_write(child) || parent.is_some_and(|p| !host.may_write(p)) {
        return Err(denied());
    }
    let child_type = live_type(c, child).await.map_err(missing_is_denied)?;
    let old = container_of(c, child).await?;
    if old.is_some_and(|o| !host.may_write(o)) {
        return Err(denied());
    }
    if let Some(p) = parent {
        if p == child {
            return Err(invalid("containment.parent", "cycle"));
        }
        let parent_type = live_type(c, p).await.map_err(missing_is_denied)?;
        if !host.accepts(&parent_type).contains(&child_type.as_str()) {
            return Err(invalid("containment.child", "kind-not-accepted"));
        }
        let above = levels_above(c, p, child, limits.depth()).await?;
        let below = height_below(c, child, limits.depth() - above).await?;
        if above + 1 + below > limits.depth() {
            return Err(invalid("containment.depth", "too-deep"));
        }
    }
    let key = key_for(c, host, limits, child, parent, at).await?;
    let hex = key.to_hex();
    c.upsert(
        &OBJECT_CONTAINMENT,
        &["child"],
        vec![
            id_value(child),
            parent.map_or(Value::Null, id_value),
            text(&hex),
        ],
    )
    .await?;
    log(
        c,
        child,
        Kind::Move,
        actor,
        now,
        &[FieldChange {
            field: "container".to_owned(),
            row_key: None,
            old: old.map(|o| LogValue::Text(super::super::codec::id_text(o))),
            // the top of the tree has no id: the word `top` (never a UUID text) keeps the change a change with a value
            new: Some(LogValue::Text(
                parent.map_or_else(|| "top".to_owned(), super::super::codec::id_text),
            )),
        }],
    )
    .await?;
    Ok(Moved {
        from: old,
        key: hex,
    })
}

/// The LIVE children of `container` (`None`: the top) that the asker may see, in order. A child the asker may not see is left out,
/// and nothing says that it exists: there is no count of the hidden.
///
/// # Errors
/// The engine's error, or a damaged row.
pub async fn children(
    c: &Conn<'_>,
    host: &dyn Placing,
    container: Option<ObjectId>,
) -> Result<Vec<ObjectId>> {
    // A container the asker may not see lists nothing: the listing of a hidden folder says nothing about what lies in it.
    if container.is_some_and(|k| !host.may_see(k)) {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for (id, _) in siblings_of(c, container, None).await? {
        let live = c
            .query(
                "SELECT 1 FROM objects WHERE id = ? AND deleted IS NULL",
                vec![id_value(id)],
            )
            .await?;
        if !live.is_empty() && host.may_see(id) {
            out.push(id);
        }
    }
    Ok(out)
}

/// Whether a stored order key reads back (a key that came from outside, for example a sync): the length bound and the format.
///
/// # Errors
/// `Invalid` with `key-too-long` or `unreadable-key`.
pub fn check_key(limits: &Limits, hex: &str) -> Result<()> {
    let key =
        Fracindex::from_hex(hex).map_err(|_| invalid("containment.order_key", "unreadable-key"))?;
    if key.bytes_len() > limits.key_bytes() {
        return Err(invalid("containment.order_key", "key-too-long"));
    }
    Ok(())
}
