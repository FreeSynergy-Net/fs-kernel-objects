//! The mark "this object was ever shared": set by the store in the same transaction as every write that widens who can see it,
//! never cleared.
//!
//! Pattern: Sealed writer (one private function sets the mark; there is no other insert into `shared_objects` than this one and the
//! migration, and no way to remove a row). The mark is the base of the erase rule of the activity log: rows on an object that was ever
//! shared are anonymised, never erased.
//!
//! The writers that call it, all of them:
//! 1. `write_object` (a put or restore of an object whose addressing — `to`, `cc`, `bto`, `bcc`, `audience` — names anybody);
//! 2. `mark_synced` (an activity of the object was handed to the hub: a sync export).
//!
//! Grants and widening of a kind's sight live in the object host, not in this store; when the store learns of them, they join this list.

use turso::{Connection, Value};

use super::rows::int;
use super::sql::{collect, exec};
use crate::{ObjectId, Result};

/// Mark one object as ever shared (idempotent).
pub(super) async fn mark_shared(c: &Connection, id: ObjectId) -> Result<()> {
    exec(
        c,
        "INSERT INTO shared_objects (object_id) SELECT ? WHERE NOT EXISTS (SELECT 1 FROM shared_objects WHERE object_id = ?)",
        vec![Value::Text(id.to_string()), Value::Text(id.to_string())],
    )
    .await?;
    Ok(())
}

/// Mark every object that has an unsynced activity up to `up_to`, just before those activities are marked as synced (the export).
pub(super) async fn mark_shared_by_sync(c: &Connection, up_to: &str) -> Result<()> {
    exec(
        c,
        "INSERT INTO shared_objects (object_id) SELECT DISTINCT object_id FROM activities WHERE synced = 0 AND id <= ? \
         AND object_id NOT IN (SELECT object_id FROM shared_objects)",
        vec![Value::Text(up_to.into())],
    )
    .await?;
    Ok(())
}

/// Whether the object was ever shared. An object the store never heard of reads as shared (the safe answer: nothing is erased on it).
pub(super) async fn shared_ever(c: &Connection, id: ObjectId) -> Result<bool> {
    let known = collect(
        c,
        "SELECT COUNT(*) FROM shared_objects WHERE object_id = ?",
        vec![Value::Text(id.to_string())],
    )
    .await?;
    if known.first().map(|r| int(&r[0])).transpose()?.unwrap_or(0) > 0 {
        return Ok(true);
    }
    let seen = collect(
        c,
        "SELECT (SELECT COUNT(*) FROM objects WHERE id = ?) + (SELECT COUNT(*) FROM activities WHERE object_id = ?)",
        vec![Value::Text(id.to_string()), Value::Text(id.to_string())],
    )
    .await?;
    Ok(seen.first().map(|r| int(&r[0])).transpose()?.unwrap_or(0) == 0)
}
