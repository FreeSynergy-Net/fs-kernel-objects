//! OV5-4: read by index. `list` pages the live objects of one kind in name order, `referencing` finds the objects whose typed
//! table points at one target through a reference column.
//!
//! Pattern: Keyset pagination (Iterator over pages, the cursor is the last key, never an offset) with a Specification for the
//! reader's sight: the sight is part of the query, so it is applied BEFORE the limit and the cursor. A hidden object is never
//! fetched, never counted and leaves no gap in a page. Deviation: none.

use std::fmt::Write;

use fs_kernel_types::{BasicValue, ObjectId, PersonRef};
use turso::Value;

use super::codec::{get_id, get_text, id_value, invalid, text};
use super::conn::Conn;
use super::error::Result;
use super::spec::{Logical, Table};

/// The most rows one page holds, whatever the caller asks.
pub const MAX_PAGE: usize = 500;

/// What the reader may see: a condition on the envelope, applied inside the query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sight {
    /// Every live object (a trusted caller, such as a repair tool).
    All,
    /// Only the objects owned by one of these persons (an empty list sees nothing).
    Owners(Vec<PersonRef>),
}

impl Sight {
    /// The `AND ...` part for the query on the envelope aliased `o`, and its values.
    pub(super) fn clause(&self) -> (String, Vec<Value>) {
        match self {
            Self::All => (String::new(), Vec::new()),
            Self::Owners(list) if list.is_empty() => (" AND 0".into(), Vec::new()),
            Self::Owners(list) => {
                let marks = vec!["?"; list.len()].join(",");
                let values = list.iter().map(|p| text(&p.id.canonical())).collect();
                (format!(" AND o.attributed_to_id IN ({marks})"), values)
            }
        }
    }
}

/// Where the next page of a `list` starts: the key of the last object of the page (name sort key, then id, so equal names keep a stable order).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursor {
    sort: String,
    id: ObjectId,
}

/// One object of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// The object.
    pub id: ObjectId,
    /// The name shown for it.
    pub name: String,
    /// Its revision.
    pub revision: u64,
}

/// A page of objects; `next` is `None` on the last page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    /// The objects, in name order.
    pub items: Vec<Listed>,
    /// Where the next page starts.
    pub next: Option<Cursor>,
}

fn size(limit: usize) -> usize {
    limit.clamp(1, MAX_PAGE)
}

/// One page of the live (not trashed) objects of `kind` that `sight` allows, in name order.
///
/// # Errors
/// The engine's error, or a damaged row.
pub async fn list(
    c: &Conn<'_>,
    kind: &str,
    sight: &Sight,
    after: Option<&Cursor>,
    limit: usize,
) -> Result<Page> {
    let n = size(limit);
    let (seen, mut params) = sight.clause();
    let mut sql = format!(
        "SELECT o.id, o.name, o.name_sort, o.rev FROM objects o WHERE o.type = ? AND o.deleted IS NULL{seen}"
    );
    params.insert(0, text(kind));
    if let Some(k) = after {
        sql.push_str(" AND (o.name_sort > ? OR (o.name_sort = ? AND o.id > ?))");
        params.extend([text(&k.sort), text(&k.sort), id_value(k.id)]);
    }
    sql.push_str(" ORDER BY o.name_sort, o.id LIMIT ?");
    params.push(Value::Integer(i64::try_from(n + 1).unwrap_or(i64::MAX)));
    let rows = c.query(&sql, params).await?;
    let mut items = Vec::new();
    let mut next = None;
    for (i, r) in rows.iter().enumerate() {
        let (id, sort) = (get_id(r, 0)?, get_text(r, 2)?);
        if i == n {
            break;
        }
        items.push(Listed {
            id,
            name: get_text(r, 1)?,
            revision: u64::try_from(super::codec::get_int(r, 3)?).unwrap_or(0),
        });
        if i + 1 == n && rows.len() > n {
            next = Some(Cursor { sort, id });
        }
    }
    Ok(Page { items, next })
}

/// Which rows of a typed table point at a target: the table, the column that names the object a row belongs to, and the reference column.
#[derive(Clone, Copy, Debug)]
pub struct Pointer<'a> {
    /// The typed table.
    pub table: &'a Table,
    /// The column of `table` that names the object the row belongs to.
    pub object: &'a str,
    /// The reference column that holds the target (the table declares an index on it; an unindexed one works, slowly).
    pub field: &'a str,
}

/// One page of the live objects that `sight` allows and whose row in `pointer.table` has `target` in `pointer.field`, in id order;
/// `after` is the last id of the page before. The second answer is where the next page starts.
///
/// # Errors
/// `Invalid` when `pointer.object` or `pointer.field` is not a reference column of the table; the engine's error.
pub async fn referencing(
    c: &Conn<'_>,
    pointer: Pointer<'_>,
    target: ObjectId,
    sight: &Sight,
    after: Option<ObjectId>,
    limit: usize,
) -> Result<(Vec<ObjectId>, Option<ObjectId>)> {
    let Pointer {
        table,
        object,
        field,
    } = pointer;
    for name in [object, field] {
        let ok = table
            .col(name)
            .is_some_and(|col| matches!(col.logical, Logical::Ref));
        if !ok {
            return Err(invalid(
                &format!("{}.{name}", table.name),
                "not a reference column",
            ));
        }
    }
    let n = size(limit);
    let (seen, mut params) = sight.clause();
    let mut sql = format!(
        "SELECT DISTINCT t.{object} FROM {} t JOIN objects o ON o.id = t.{object} WHERE t.{field} = ? AND o.deleted IS NULL{seen}",
        table.name
    );
    params.insert(0, id_value(target));
    if let Some(a) = after {
        let _ = write!(sql, " AND t.{object} > ?");
        params.push(id_value(a));
    }
    let _ = write!(sql, " ORDER BY t.{object} LIMIT ?");
    params.push(Value::Integer(i64::try_from(n + 1).unwrap_or(i64::MAX)));
    let rows = c.query(&sql, params).await?;
    let mut ids: Vec<ObjectId> = rows.iter().map(|r| get_id(r, 0)).collect::<Result<_>>()?;
    let next = if ids.len() > n {
        ids.truncate(n);
        ids.last().copied()
    } else {
        None
    };
    Ok((ids, next))
}
