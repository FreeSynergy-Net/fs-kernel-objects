//! The parts of a composite object as rows beside the record: written with the record in one transaction, read back in order.
//!
//! Pattern: Transaction script (in the caller's transaction), like the link rows. The rows are the PARTS of the object, not derived
//! data: the canonical text of the whole is computed from them and never stored. One value column per storage kind (text and
//! reference first); which column a part uses is fixed by the part itself (`SlotValue`), never guessed from its content. Reading
//! hands the rows to the kind crate, which re-runs the leaf's own check (`fs_object::Slots::from_rows`): a stored value is checked
//! again and never repaired. A reference has no foreign key: a deleted target leaves the slot reading as gone.

use fs_kernel_types::ObjectId;
use fs_object::{SlotRow, SlotValue, Word, WritePlan};
use turso::Value;
use uuid::Uuid;

use super::codec::{
    damaged, get_id, get_int, get_opt_text, get_text, id_value, int, invalid, opt_text, text,
};
use super::conn::Conn;
use super::error::Result;
use super::tables_more::OBJECT_SLOT;

/// The id of the store layer for an id of the contract crate.
fn store_id(id: fs_object::ObjectId) -> ObjectId {
    ObjectId(*id.as_uuid().as_bytes())
}

/// The id of the contract crate for a stored id (a stored id that is no `UUIDv7` is a damaged row).
fn contract_id(id: ObjectId) -> Result<fs_object::ObjectId> {
    fs_object::ObjectId::from_uuid(Uuid::from_bytes(id.0)).map_err(|_| damaged("slot reference"))
}

/// Write the parts a plan of the record words asks for, inside the transaction of the record write. THE rule, in one place:
/// `Create`, `Change` and `Restore` carry the parts and replace the stored ones; a soft `Delete` touches NOTHING (the parts stay, so
/// a `Restore` finds them and rebuilds the same slots); `Purge` clears them; the final delete of the record removes them by cascade.
///
/// # Errors
/// As [`replace`] and [`clear`].
pub async fn apply(c: &Conn<'_>, object: ObjectId, plan: &WritePlan) -> Result<()> {
    match plan.word() {
        Word::Delete => Ok(()),
        Word::Purge => clear(c, object).await,
        Word::Create | Word::Change | Word::Restore => replace(c, object, plan.rows()).await,
        // `Word` is non-exhaustive: a word this store does not know is refused, never treated as a replace.
        _ => Err(invalid("plan.word", "unknown record word")),
    }
}

/// Replace the parts of `object` by `rows` (in the order given). Told inside the transaction of the record write; an empty list
/// clears them. Do not call it for a soft `Delete` (use [`apply`], which knows the rule).
///
/// # Errors
/// `Invalid` when the record does not exist (foreign key), a slot repeats a position, or a part has a value this store cannot keep;
/// or the engine's error.
pub async fn replace(c: &Conn<'_>, object: ObjectId, rows: &[SlotRow]) -> Result<()> {
    clear(c, object).await?;
    let mut seen: Vec<(&str, i64)> = Vec::new();
    for (ord, row) in rows.iter().enumerate() {
        let ord = i64::try_from(ord).map_err(|_| invalid("object_slot.ord", "too many"))?;
        let seq = i64::try_from(seen.iter().filter(|(s, _)| *s == row.slot).count())
            .map_err(|_| invalid("object_slot.seq", "too many"))?;
        seen.push((row.slot.as_str(), seq));
        let (value_text, value_ref, value_ref_kind) = match &row.value {
            SlotValue::Text(value) => (opt_text(Some(value)), Value::Null, Value::Null),
            SlotValue::Ref { id, kind } => {
                (Value::Null, id_value(store_id(*id)), opt_text(Some(kind)))
            }
            _ => return Err(invalid("object_slot.value", "unknown storage kind")),
        };
        c.insert(
            &OBJECT_SLOT,
            vec![
                id_value(object),
                text(&row.slot),
                int(seq),
                int(ord),
                text(&row.kind),
                int(i64::from(row.kind_version)),
                value_text,
                value_ref,
                value_ref_kind,
            ],
        )
        .await?;
    }
    Ok(())
}

/// The parts of `object` are gone: its rows go.
///
/// # Errors
/// The engine's error.
pub async fn clear(c: &Conn<'_>, object: ObjectId) -> Result<()> {
    c.exec(
        "DELETE FROM object_slot WHERE object = ?",
        vec![id_value(object)],
    )
    .await
    .map(|_| ())
}

/// The parts of `object`, in the order they were written. The kind crate checks every one again.
///
/// # Errors
/// The engine's error, or a damaged row (both value columns set or none, a reference without its kind, a version out of range).
pub async fn rows(c: &Conn<'_>, object: ObjectId) -> Result<Vec<SlotRow>> {
    let sql = "SELECT slot, kind, kind_version, value_text, value_ref, value_ref_kind FROM object_slot \
               WHERE object = ? ORDER BY ord";
    let found = c.query(sql, vec![id_value(object)]).await?;
    found
        .iter()
        .map(|r| {
            let value = match (get_opt_text(r, 3)?, r.get(4)) {
                (Some(value), Some(Value::Null) | None) => SlotValue::Text(value),
                (None, Some(Value::Text(_))) => SlotValue::Ref {
                    id: contract_id(get_id(r, 4)?)?,
                    kind: get_opt_text(r, 5)?.ok_or_else(|| damaged("slot reference kind"))?,
                },
                _ => return Err(damaged("slot value")),
            };
            Ok(SlotRow {
                slot: get_text(r, 0)?,
                kind: get_text(r, 1)?,
                kind_version: u32::try_from(get_int(r, 2)?)
                    .map_err(|_| damaged("slot kind version"))?,
                value,
            })
        })
        .collect()
}

/// Whether the target of a reference row reads as GONE: the object does not exist, is in the trash, or is an object of ANOTHER kind than
/// the one the row names (all three give the same answer, so a reference never tells which). A part that is no reference is never
/// gone. The row stays (no foreign key by design); the reader shows the slot as gone, never an error and never a value. This checks
/// existence and kind only: the caller's own right to see the target is the reader's check (card PA-6b).
///
/// # Errors
/// The engine's error.
pub async fn gone(c: &Conn<'_>, row: &SlotRow) -> Result<bool> {
    let SlotValue::Ref { id, kind } = &row.value else {
        return Ok(false);
    };
    let found = c
        .query(
            "SELECT type, deleted FROM objects WHERE id = ?",
            vec![id_value(store_id(*id))],
        )
        .await?;
    Ok(match found.first() {
        None => true,
        Some(r) => get_text(r, 0)? != *kind || !matches!(r.get(1), Some(Value::Null) | None),
    })
}
