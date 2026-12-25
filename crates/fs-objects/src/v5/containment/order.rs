//! The order of the siblings: the sparse key (a fractional index) and the rows of one container in order.
//!
//! Pattern: Transaction script; the key math is the crate `fracindex`, not ours.

use fracindex::Fracindex;
use fs_kernel_types::ObjectId;

use super::super::codec::{get_id, get_text, id_value, invalid};
use super::super::conn::Conn;
use super::super::error::Result;
use super::limits::{Limits, Placing, Position};

/// The new order key for `child` among the children of `parent`, at `at`.
pub(super) async fn key_for(
    c: &Conn<'_>,
    host: &dyn Placing,
    limits: &Limits,
    child: ObjectId,
    parent: Option<ObjectId>,
    at: Position,
) -> Result<Fracindex> {
    // A row whose key does not read has no place in the order: it is left out here (and listed last by `children`).
    let siblings: Vec<(ObjectId, Fracindex)> = siblings_of(c, parent, Some(child))
        .await?
        .into_iter()
        .filter_map(|(id, key)| key.map(|k| (id, k)))
        .collect();
    let (lower, upper) = match at {
        Position::First => (None, siblings.first().map(|s| s.1.clone())),
        Position::Last => (siblings.last().map(|s| s.1.clone()), None),
        Position::After(sibling) => {
            // a sibling the asker may not see answers like one that is not there
            if !host.may_see(sibling) {
                return Err(invalid("containment.position", "unknown-sibling"));
            }
            let i = siblings
                .iter()
                .position(|s| s.0 == sibling)
                .ok_or_else(|| invalid("containment.position", "unknown-sibling"))?;
            (
                Some(siblings[i].1.clone()),
                siblings.get(i + 1).map(|s| s.1.clone()),
            )
        }
    };
    let mut builder = Fracindex::builder();
    if let Some(l) = lower.as_ref() {
        builder = builder.after(l);
    }
    if let Some(u) = upper.as_ref() {
        builder = builder.before(u);
    }
    let key = builder
        .build()
        .map_err(|_| invalid("containment.order_key", "no-room"))?;
    if key.bytes_len() > limits.key_bytes() {
        return Err(invalid("containment.order_key", "key-too-long"));
    }
    Ok(key)
}

/// The rows of one container in order (the key, then the id), optionally without `skip`.
pub(super) async fn siblings_of(
    c: &Conn<'_>,
    parent: Option<ObjectId>,
    skip: Option<ObjectId>,
) -> Result<Vec<(ObjectId, Option<Fracindex>)>> {
    let (sql, params) = match parent {
        Some(p) => (
            "SELECT child, order_key FROM object_containment WHERE parent = ? ORDER BY order_key, child",
            vec![id_value(p)],
        ),
        None => (
            "SELECT child, order_key FROM object_containment WHERE parent IS NULL ORDER BY order_key, child",
            Vec::new(),
        ),
    };
    let mut out = Vec::new();
    for r in c.query(sql, params).await? {
        let id = get_id(&r, 0)?;
        if Some(id) == skip {
            continue;
        }
        // one unreadable key must not break the listing of the whole container: the row is kept and sorts last
        let key = Fracindex::from_hex(&get_text(&r, 1)?).ok();
        out.push((id, key));
    }
    // The hex order of the SQL is the byte order; the key's own order is the truth, so the rows are put in it once more.
    out.sort_by(|a, b| {
        let by_key = match (&a.1, &b.1) {
            (Some(x), Some(y)) => x.cmp(y),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        };
        by_key.then_with(|| a.0.0.cmp(&b.0.0))
    });
    Ok(out)
}
