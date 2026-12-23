//! One UNIT of write: the envelope of one object (made, or compare-and-set under the revision the caller saw), the rows of its typed
//! tables and its activity with the typed field changes, all in ONE transaction. Nothing of it is visible unless all of it is.
//!
//! Pattern: Unit of Work over `Store::begin` (a transaction script that a caller used to compose by hand: OV5-1 of the S-8 batch). The id
//! of the activity is made inside the transaction by `log` (strictly monotonic `UUIDv7`, writers are serialised by `BEGIN IMMEDIATE`), so the
//! order of the activity ids is the order of the commits. Deviation: none.

use fs_kernel_types::{ObjectId, PersonRef, Revision};
use turso::Value;

use super::conn::Conn;
use super::envelope;
use super::error::Result;
use super::log::{FieldChange, Kind, log_stamped};
use super::spec::Table;
use super::stamp::Stamp;
use super::store::Store;

/// What happens to the envelope of the object.
#[derive(Clone, Copy, Debug)]
pub enum Put<'a> {
    /// A new object of `kind` with `name` (revision 1).
    Create {
        /// The kind key of the object (`Note`).
        kind: &'a str,
        /// The name shown for it.
        name: &'a str,
    },
    /// The object changes: compare-and-set under `expect`, the new revision is `expect + 1`.
    Update {
        /// The revision the caller saw (a stale one is `Error::Changed`).
        expect: Revision,
        /// A new name, if the name changes.
        name: Option<&'a str>,
    },
}

/// One row written into a typed table of the program (insert, or update on the primary key `key`).
#[derive(Clone, Debug)]
pub struct RowWrite<'a> {
    /// The table.
    pub table: &'a Table,
    /// The columns of the primary key.
    pub key: &'a [&'a str],
    /// The values, one per column of `table` in order.
    pub values: Vec<Value>,
}

/// One unit of write.
#[derive(Clone, Debug)]
pub struct Unit<'a> {
    /// The object.
    pub object: ObjectId,
    /// The envelope step.
    pub put: Put<'a>,
    /// The kind of the activity (AS2 word).
    pub activity: Kind,
    /// Who acts; for a new object also its owner.
    pub actor: &'a PersonRef,
    /// The time, milliseconds since the epoch.
    pub now: i64,
    /// The rows of the typed tables.
    pub rows: Vec<RowWrite<'a>>,
    /// The field changes of the activity (the before and after images).
    pub changes: Vec<FieldChange>,
    /// Where the change came from, its command, run and step; the revision after the write is filled in by `put_and_log`.
    pub stamp: Stamp,
}

async fn apply(c: &Conn<'_>, u: &Unit<'_>) -> Result<Revision> {
    let revision = match u.put {
        Put::Create { kind, name } => {
            envelope::insert(c, u.object, kind, name, u.actor, u.now).await?;
            Revision::read(1)
        }
        Put::Update { expect, name } => envelope::bump(c, u.object, expect, name, u.now).await?,
    };
    for row in &u.rows {
        c.upsert(row.table, row.key, row.values.clone()).await?;
    }
    let stamp = Stamp {
        revision: Some(revision),
        ..u.stamp.clone()
    };
    log_stamped(c, u.object, u.activity, u.actor, u.now, &u.changes, &stamp).await?;
    Ok(revision)
}

/// Writes the whole unit in one transaction and answers the revision the object has after it.
///
/// # Errors
/// `Changed { current }` for a stale `expect`, `NotFound`, `Invalid` (a value that does not fit its column) or the engine's error; in each
/// case nothing of the unit is written.
pub async fn put_and_log(store: &Store, unit: &Unit<'_>) -> Result<Revision> {
    let c = store.begin().await?;
    let r = apply(&c, unit).await;
    let out = c.finish(r).await;
    if out.is_ok() {
        store.committed();
    }
    out
}
