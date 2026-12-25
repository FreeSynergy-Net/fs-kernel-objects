//! The migration from schema 7 to 8: numbers the old rows of every owner and starts the per-owner counters.
//!
//! Pattern: none (one step of the migration, kept apart so `migration.rs` stays small).

use turso::{Connection, Value};

use super::migration::add_missing_columns;
use super::rows::int;
use super::schema::{V8_ALTER, V8_TABLES};
use super::sql::{collect, exec};
use crate::Result;

/// 7 -> 8: the `owner_seq` column and the table `activity_counters`. Every old row WITH an owner is numbered in its owner's log,
/// ascending by id, from 1, and the counter of the owner is set to the last number. Old rows WITHOUT an owner stay un-numbered (NULL)
/// and outside every gap proof; from this version on `log` refuses a row without an owner, so that set never grows. One-way: an older
/// fs-objects refuses a file of schema 8 as "newer".
pub(super) async fn v7_to_v8(c: &Connection) -> Result<()> {
    add_missing_columns(c, &V8_ALTER).await?;
    c.execute_batch(V8_TABLES).await?;
    let owners = collect(
        c,
        "SELECT DISTINCT owner_id, owner_art FROM activities WHERE owner_id != '' AND owner_seq IS NULL",
        vec![],
    )
    .await?;
    for owner in owners {
        let rows = collect(
            c,
            "SELECT id FROM activities WHERE owner_id = ? AND owner_art = ? AND owner_seq IS NULL ORDER BY id",
            vec![owner[0].clone(), owner[1].clone()],
        )
        .await?;
        let mut last = 0_i64;
        let before = collect(
            c,
            "SELECT high FROM activity_counters WHERE owner_id = ? AND owner_art = ?",
            vec![owner[0].clone(), owner[1].clone()],
        )
        .await?;
        if let Some(r) = before.first() {
            last = int(&r[0])?;
        }
        for row in rows {
            last += 1;
            exec(
                c,
                "UPDATE activities SET owner_seq = ? WHERE id = ?",
                vec![Value::Integer(last), row[0].clone()],
            )
            .await?;
        }
        exec(
            c,
            "DELETE FROM activity_counters WHERE owner_id = ? AND owner_art = ?",
            vec![owner[0].clone(), owner[1].clone()],
        )
        .await?;
        exec(
            c,
            "INSERT INTO activity_counters (owner_id, owner_art, high) VALUES (?, ?, ?)",
            vec![owner[0].clone(), owner[1].clone(), Value::Integer(last)],
        )
        .await?;
    }
    Ok(())
}
