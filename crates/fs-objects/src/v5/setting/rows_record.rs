//! Profile records (`settings_record_*`): one tree per (subject, name), the content before the last write, and a lock reason.
//!
//! Pattern: Repository over the [`Store`](crate::v5::Store) with Value Objects for the rows; one transaction per write, with
//! `rev + 1`. Plain keeping, NO rules: names are keyed exactly, and who may write or lock is the caller's matter.

use fs_kernel_types::Utc;

use super::SettingRows;
use super::prim::{bump, revision};
use super::tables::{RECORD_LOCK, RECORD_NODE, RECORD_VALUE};
use crate::v5::codec::{damaged, get_int, get_opt_int, get_text, int, invalid, opt_int, text};
use crate::v5::conn::Conn;
use crate::v5::error::Result;

const NOW: &str = "now";
const EARLIER: &str = "earlier";

/// One node of a record. A record is a list of nodes in pre-order: its index is the `seq`, the first one is the root and
/// its `id` is the name of the record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordNode {
    /// The index of the node above; `None` only for the root.
    pub parent: Option<i64>,
    /// The identity.
    pub id: String,
    /// The kind.
    pub kind: String,
    /// How it hangs on its parent.
    pub role: String,
    /// The values as `(path, text)`, in their order.
    pub values: Vec<(String, String)>,
}

/// A record as read: when it was written, and its nodes.
struct Kept {
    name: String,
    at: i64,
    nodes: Vec<RecordNode>,
}

/// The records of `subject` in `slot`, by name (all of them, or the one called `name`).
async fn load(c: &Conn<'_>, subject: &str, name: Option<&str>, slot: &str) -> Result<Vec<Kept>> {
    let mut params = vec![text(subject), text(slot)];
    let one = name.map_or("", |n| {
        params.push(text(n));
        " AND name = ?"
    });
    let nodes = c
        .query(
            &format!(
                "SELECT name, parent, id, kind, role, kept FROM settings_record_node \
                 WHERE subject = ? AND slot = ?{one} ORDER BY name, seq"
            ),
            params.clone(),
        )
        .await?;
    let mut out: Vec<Kept> = Vec::new();
    for r in &nodes {
        let name = get_text(r, 0)?;
        if out.last().is_none_or(|k| k.name != name) {
            out.push(Kept {
                name,
                at: get_int(r, 5)?,
                nodes: Vec::new(),
            });
        }
        if let Some(k) = out.last_mut() {
            k.nodes.push(RecordNode {
                parent: get_opt_int(r, 1)?,
                id: get_text(r, 2)?,
                kind: get_text(r, 3)?,
                role: get_text(r, 4)?,
                values: Vec::new(),
            });
        }
    }
    let values = c
        .query(
            &format!(
                "SELECT name, seq, path, text FROM settings_record_value \
                 WHERE subject = ? AND slot = ?{one} ORDER BY name, seq, pos"
            ),
            params,
        )
        .await?;
    for r in &values {
        let name = get_text(r, 0)?;
        let seq = usize::try_from(get_int(r, 1)?).ok();
        let node = out
            .binary_search_by(|k| k.name.as_str().cmp(&name))
            .ok()
            .and_then(|at| out[at].nodes.get_mut(seq?))
            .ok_or_else(|| damaged("settings_record_value"))?;
        node.values.push((get_text(r, 2)?, get_text(r, 3)?));
    }
    Ok(out)
}

/// Writes the rows of one record into `slot` (which holds nothing of this name).
async fn insert(
    c: &Conn<'_>,
    subject: &str,
    name: &str,
    slot: &str,
    nodes: &[RecordNode],
    at: i64,
) -> Result<()> {
    for (seq, n) in (0_i64..).zip(nodes) {
        let key = [text(subject), text(name), text(slot), int(seq)];
        let mut row = key.to_vec();
        row.extend([
            opt_int(n.parent),
            text(&n.id),
            text(&n.kind),
            text(&n.role),
            int(at),
        ]);
        c.insert(&RECORD_NODE, row).await?;
        for (pos, (path, value)) in (0_i64..).zip(&n.values) {
            let mut row = key.to_vec();
            row.extend([int(pos), text(path), text(value)]);
            c.insert(&RECORD_VALUE, row).await?;
        }
    }
    Ok(())
}

/// Removes one slot of a record; its values go by the foreign key.
async fn delete(c: &Conn<'_>, subject: &str, name: &str, slot: &str) -> Result<()> {
    c.exec(
        "DELETE FROM settings_record_node WHERE subject = ? AND name = ? AND slot = ?",
        vec![text(subject), text(name), text(slot)],
    )
    .await
    .map(|_| ())
}

/// The content now (if there is one) becomes the earlier one; without it the earlier one stays. `true` = there was one.
async fn retire(c: &Conn<'_>, subject: &str, name: &str) -> Result<bool> {
    let Some(old) = load(c, subject, Some(name), NOW).await?.pop() else {
        return Ok(false);
    };
    delete(c, subject, name, EARLIER).await?;
    delete(c, subject, name, NOW).await?;
    insert(c, subject, name, EARLIER, &old.nodes, old.at).await?;
    Ok(true)
}

impl SettingRows<'_> {
    /// The current records of `subject`, by name.
    ///
    /// # Errors
    /// The engine's.
    pub async fn records(&self, subject: &str) -> Result<Vec<Vec<RecordNode>>> {
        let c = self.store.read().await;
        let all = load(&c, subject, None, NOW).await?;
        Ok(all.into_iter().map(|k| k.nodes).collect())
    }

    /// What `name` held before its last `put_record` or `remove_record`.
    ///
    /// # Errors
    /// The engine's.
    pub async fn record_earlier(
        &self,
        subject: &str,
        name: &str,
    ) -> Result<Option<Vec<RecordNode>>> {
        let c = self.store.read().await;
        let mut found = load(&c, subject, Some(name), EARLIER).await?;
        Ok(found.pop().map(|k| k.nodes))
    }

    /// Keeps `nodes` under the id of the first one; the content before becomes the earlier one. Returns the new `rev`.
    ///
    /// # Errors
    /// `Invalid` `settings_record_node.seq` `unknown` for an empty list; the engine's (a `parent` that is not above its
    /// node, a root with a parent). Nothing changed then.
    pub async fn put_record(&self, subject: &str, nodes: &[RecordNode], at: Utc) -> Result<i64> {
        let Some(root) = nodes.first() else {
            return Err(invalid("settings_record_node.seq", "unknown"));
        };
        let c = self.store.begin().await?;
        let r = async {
            retire(&c, subject, &root.id).await?;
            insert(&c, subject, &root.id, NOW, nodes, at.millis()).await?;
            bump(&c).await
        }
        .await;
        c.finish(r).await
    }

    /// Removes `name`; its content becomes the earlier one. Returns the `rev`; an absent name changes nothing and keeps it.
    ///
    /// # Errors
    /// The engine's.
    pub async fn remove_record(&self, subject: &str, name: &str) -> Result<i64> {
        let c = self.store.begin().await?;
        let r = async {
            if retire(&c, subject, name).await? {
                bump(&c).await
            } else {
                revision(&c).await
            }
        }
        .await;
        c.finish(r).await
    }

    /// The reason of the lock on `name`, if it is locked.
    ///
    /// # Errors
    /// The engine's.
    pub async fn record_lock(&self, subject: &str, name: &str) -> Result<Option<String>> {
        let rows = self
            .store
            .read()
            .await
            .query(
                "SELECT reason FROM settings_record_lock WHERE subject = ? AND name = ?",
                vec![text(subject), text(name)],
            )
            .await?;
        rows.first().map(|r| get_text(r, 0)).transpose()
    }

    /// Sets (`Some` reason) or lifts the lock. Returns the `rev`; lifting a lock that is not there keeps it.
    ///
    /// # Errors
    /// The engine's (an empty reason is refused by the table). Nothing changed then.
    pub async fn set_record_lock(
        &self,
        subject: &str,
        name: &str,
        reason: Option<&str>,
    ) -> Result<i64> {
        let c = self.store.begin().await?;
        let r = async {
            let key = vec![text(subject), text(name)];
            if let Some(why) = reason {
                let mut row = key;
                row.push(text(why));
                c.upsert(&RECORD_LOCK, &["subject", "name"], row).await?;
            } else {
                let lifted = c
                    .exec(
                        "DELETE FROM settings_record_lock WHERE subject = ? AND name = ?",
                        key,
                    )
                    .await?;
                if lifted == 0 {
                    return revision(&c).await;
                }
            }
            bump(&c).await
        }
        .await;
        c.finish(r).await
    }
}
