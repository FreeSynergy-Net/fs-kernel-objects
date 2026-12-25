//! The person's share choices as rows beside the record: written with it in one transaction, read back for the door.
//!
//! Pattern: Transaction script (in the caller's transaction), like the slot rows. The contract crate (`fs_object::ShareChoices`) refuses
//! a `Never` slot before a row exists and again when the rows are read back (`ShareChoices::from_rows`), so a damaged store cannot
//! share what the kind forbids. No row means not shared.

use fs_kernel_types::ObjectId;
use fs_object::{ShareRow, Word};

use super::codec::{boolean, damaged, get_bool, get_int, get_text, id_value, int, invalid, text};
use super::conn::Conn;
use super::error::Result;
use super::tables_more::OBJECT_SHARE;

/// Write the choices a record word asks for, in the transaction of the record write. THE rule, in one place: `Create` and `Change`
/// store `kept` (for a `Change` the result of `ShareChoices::kept_after`, so a choice never lands on another part; for a `Create` none);
/// a soft `Delete` and a `Restore` touch nothing (the choices stay with the parts they were made for); `Purge` clears them; the final
/// delete of the record removes them by cascade. A word this store does not know is refused.
///
/// # Errors
/// As [`replace`] and [`clear`], or `Invalid` for an unknown word.
pub async fn apply(c: &Conn<'_>, object: ObjectId, word: Word, kept: &[ShareRow]) -> Result<()> {
    match word {
        Word::Delete | Word::Restore => Ok(()),
        Word::Purge => clear(c, object).await,
        Word::Create | Word::Change => replace(c, object, kept).await,
        _ => Err(invalid("word", "unknown record word")),
    }
}

/// Replace the choices of `object` by `rows`. Told inside the transaction of the record write; an empty list clears them.
///
/// # Errors
/// `Invalid` when the record does not exist (foreign key) or the same part is chosen twice; or the engine's error.
pub async fn replace(c: &Conn<'_>, object: ObjectId, rows: &[ShareRow]) -> Result<()> {
    clear(c, object).await?;
    for row in rows {
        c.insert(
            &OBJECT_SHARE,
            vec![
                id_value(object),
                text(&row.slot),
                int(i64::from(row.seq)),
                boolean(row.shared),
            ],
        )
        .await?;
    }
    Ok(())
}

/// The record is gone or the person withdrew every choice: its rows go.
///
/// # Errors
/// The engine's error.
pub async fn clear(c: &Conn<'_>, object: ObjectId) -> Result<()> {
    c.exec(
        "DELETE FROM object_share WHERE object = ?",
        vec![id_value(object)],
    )
    .await
    .map(|_| ())
}

/// The choices of `object`, ordered by slot and position. The contract checks every one again.
///
/// # Errors
/// The engine's error, or a damaged row (a position out of range).
pub async fn rows(c: &Conn<'_>, object: ObjectId) -> Result<Vec<ShareRow>> {
    let sql = "SELECT slot, seq, shared FROM object_share WHERE object = ? ORDER BY slot, seq";
    let found = c.query(sql, vec![id_value(object)]).await?;
    found
        .iter()
        .map(|r| {
            Ok(ShareRow {
                slot: get_text(r, 0)?,
                seq: u32::try_from(get_int(r, 1)?).map_err(|_| damaged("share position"))?,
                shared: get_bool(r, 2)?,
            })
        })
        .collect()
}
