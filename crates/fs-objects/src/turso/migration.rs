//! Schema creation and migration to [`SCHEMA_VERSION`].
//!
//! Pattern: Template method — detect the current version, then run the one matching step inside
//! a single transaction (`in_tx`); newer databases are refused.

use std::path::Path;

use fs_kernel_types::BasicValue as _;
use turso::{Connection, Value};

use super::consent::{MigrationPlan, MigrationPolicy};
use super::fold::fold_complete;
use super::options::OpenOptions;

use super::identity::ensure_identity;
use super::rows::{opt_int, text};
use super::schema::{
    INDEXES, SCHEMA, SCHEMA_VERSION, V3_ALTER, V3_TABLES, V5_ALTER, V6_ALTER, V7_ALTER,
};
use super::sql::{collect, exec};
use super::tx::in_tx;
use crate::{Error, PersonRef, Result, art_word, sort_key};

/// Bring the database to [`SCHEMA_VERSION`]: create it, or migrate a 0.1 database.
pub(super) async fn migrate(c: &Connection, opts: &OpenOptions, file: Option<&Path>) -> Result<()> {
    let current = detect_version(c).await?;
    if current > SCHEMA_VERSION {
        return Err(Error::Backend(format!(
            "database schema version {current} is newer than this fs-objects ({SCHEMA_VERSION})"
        )));
    }
    let plan = MigrationPlan::from_version(current);
    if !plan.is_empty() {
        // The question comes BEFORE anything is written: a refusal leaves the file byte for byte as it was.
        let agreed = opts
            .migration_consent
            .is_some_and(|consent| consent.covers(&plan));
        if opts.migration_policy == MigrationPolicy::AskFirst && !agreed {
            return Err(Error::MigrationNeedsConsent {
                from: plan.from(),
                to: plan.to(),
            });
        }
        // "Allow" is no question, not no snapshot: a file store keeps the way back before every one-way step.
        if let (true, Some(file)) = (plan.one_way(), file) {
            snapshot_before(c, file, &plan, opts).await?;
        }
    }
    migrate_in_tx(c, opts.owner.as_ref()).await
}

/// The snapshot beside the store (never a shared temp folder): the write-ahead log is folded into the file first, the room is checked,
/// the copy is owner-only and verified. A failure here is a refusal to migrate.
async fn snapshot_before(
    c: &Connection,
    file: &Path,
    plan: &MigrationPlan,
    opts: &OpenOptions,
) -> Result<()> {
    let refuse = |why: String| Error::SnapshotFailed(why);
    // The answer is (busy, log frames, checkpointed frames): the copy is whole only when nobody blocked the fold (busy 0) and every
    // frame of the log reached the file. Anything else leaves committed data in the `-wal`, which the copy does not take.
    let fold = |e: turso::Error| refuse(format!("the log could not be folded into the file: {e}"));
    let mut rows = c
        .query("PRAGMA wal_checkpoint(TRUNCATE)", ())
        .await
        .map_err(fold)?;
    let mut answers = Vec::new();
    while let Some(row) = rows.next().await.map_err(fold)? {
        let at = |i| match row.get_value(i) {
            Ok(Value::Integer(n)) => Some(n),
            _ => None,
        };
        answers.push((at(0), at(1), at(2)));
    }
    if !fold_complete(&answers) {
        return Err(refuse(format!(
            "the log was not folded completely into the file (another connection holds it): {answers:?}"
        )));
    }
    let size = std::fs::metadata(file)
        .map_err(|e| refuse(format!("the store file cannot be read: {e}")))?
        .len();
    crate::snapshot::room_for(
        crate::snapshot::free_bytes(file),
        size.saturating_add(opts.snapshots.margin),
    )
    .map_err(|e| refuse(e.to_string()))?;
    crate::snapshot::snapshot_file(file, &format!(".pre-v{}.snap", plan.from()), false)
        .map(|_| ())
        .map_err(|e| refuse(e.to_string()))
}

async fn migrate_in_tx(c: &Connection, owner: Option<&PersonRef>) -> Result<()> {
    // The version is read inside the transaction: of several first opens at once, the later ones see the
    // finished schema and do nothing (`in_tx` waits for the writer lock).
    in_tx(c, async {
        let current = detect_version(c).await?;
        if current > SCHEMA_VERSION {
            return Err(Error::Backend(format!(
                "database schema version {current} is newer than this fs-objects ({SCHEMA_VERSION})"
            )));
        }
        if current == SCHEMA_VERSION {
            return Ok(());
        }
        if current == 0 {
            c.execute_batch(SCHEMA).await?;
        } else {
            if current == 1 {
                v1_to_v2(c).await?;
            }
            if current < 4 {
                v2_to_v4(c).await?;
            }
            if current < 5 {
                v4_to_v5(c, owner).await?;
            }
            v5_to_v6(c).await?;
            v6_to_v7(c).await?;
            super::migration_v8::v7_to_v8(c).await?;
            super::migration_v8::v8_to_v9(c).await?;
        }
        ensure_identity(c).await?;
        c.execute_batch(INDEXES).await?;
        exec(c, "DELETE FROM schema_version", vec![]).await?;
        exec(
            c,
            "INSERT INTO schema_version (version) VALUES (?)",
            vec![Value::Integer(SCHEMA_VERSION)],
        )
        .await?;
        Ok(())
    })
    .await
}

/// 0 = empty database, 1 = 0.1 (tables but no version table), else the stored version.
pub(super) async fn detect_version(c: &Connection) -> Result<i64> {
    let tables: Vec<String> = collect(
        c,
        "SELECT name FROM sqlite_master WHERE type = 'table'",
        vec![],
    )
    .await?
    .iter()
    .map(|r| text(&r[0]))
    .collect::<Result<_>>()?;
    let has = |n: &str| tables.iter().any(|t| t == n);
    Ok(if has("schema_version") {
        let rows = collect(c, "SELECT MAX(version) FROM schema_version", vec![]).await?;
        rows.first()
            .and_then(|r| opt_int(&r[0]).ok().flatten())
            .unwrap_or(0)
    } else {
        i64::from(has("objects"))
    })
}

/// 1 -> 2: first-class envelope fields, normalised sort/search keys.
async fn v1_to_v2(c: &Connection) -> Result<()> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_version (version INTEGER NOT NULL);
         ALTER TABLE objects ADD COLUMN describes TEXT;
         ALTER TABLE objects ADD COLUMN start_time INTEGER;
         ALTER TABLE objects ADD COLUMN end_time INTEGER;
         ALTER TABLE objects ADD COLUMN name_sort TEXT NOT NULL DEFAULT '';
         ALTER TABLE index_fields ADD COLUMN value_norm TEXT NOT NULL DEFAULT '';",
    )
    .await?;
    for r in collect(c, "SELECT id, name FROM objects", vec![]).await? {
        exec(
            c,
            "UPDATE objects SET name_sort = ? WHERE id = ?",
            vec![Value::Text(sort_key(&text(&r[1])?)), r[0].clone()],
        )
        .await?;
    }
    for r in collect(c, "SELECT rowid, value FROM index_fields", vec![]).await? {
        exec(
            c,
            "UPDATE index_fields SET value_norm = ? WHERE rowid = ?",
            vec![Value::Text(sort_key(&text(&r[1])?)), r[0].clone()],
        )
        .await?;
    }
    Ok(())
}

/// 2 or 3 -> 4: tables and the `redacted` column, each only if missing (a file written by the unreleased
/// version 3 has `unlogged_ids` and no `redacted`, a version 2 file has neither). Existing rows and logs
/// read unchanged. Ids written unlogged by 0.3 cannot be told apart from objects whose log was compacted,
/// so they are not marked; see `DESIGN.md`. The identity is added by `ensure_identity` right after.
async fn v2_to_v4(c: &Connection) -> Result<()> {
    c.execute_batch(V3_TABLES).await?;
    let cols = collect(
        c,
        "SELECT name FROM pragma_table_info('activities')",
        vec![],
    )
    .await?;
    let has_redacted = cols
        .iter()
        .any(|r| text(&r[0]).is_ok_and(|n| n == "redacted"));
    if !has_redacted {
        c.execute_batch(V3_ALTER).await?;
    }
    Ok(())
}

/// 4 -> 5: owner, revision and origin columns. Existing rows get the owner the store is opened with (empty if it
/// is opened without one: they read as `owner: None`), revision 1 on objects, and no origin. Unique step index and
/// the origin indexes come with `INDEXES` right after.
async fn v4_to_v5(c: &Connection, owner: Option<&PersonRef>) -> Result<()> {
    add_missing_columns(c, &V5_ALTER).await?;
    if let Some(p) = owner {
        let art = art_word(p.art)?;
        let vals = || vec![Value::Text(p.id.canonical()), Value::Text(art.into())];
        exec(c, "UPDATE objects SET owner_id = ?, owner_art = ?", vals()).await?;
        exec(
            c,
            "UPDATE activities SET owner_id = ?, owner_art = ?",
            vals(),
        )
        .await?;
    }
    Ok(())
}

/// 5 -> 6: the `step_print` column (fingerprint of the request behind a step). Old rows stay NULL: a step without a
/// fingerprint is a repetition as before. One-way: fs-objects 0.1.0 refuses a file of schema 6 as "newer".
async fn v5_to_v6(c: &Connection) -> Result<()> {
    add_missing_columns(c, &V6_ALTER).await
}

/// 6 -> 7: the `command` column (the key of the command behind the head of a unit). Old rows stay NULL: `command_of` names nothing for
/// them (a revert is refused, never guessed). One-way: an older fs-objects refuses a file of schema 7 as "newer".
async fn v6_to_v7(c: &Connection) -> Result<()> {
    add_missing_columns(c, &V7_ALTER).await
}

/// Run each `ALTER TABLE <t> ADD COLUMN <c> ...` only if the column is missing (a file that was opened half-way, or a
/// test file with a lowered version).
pub(super) async fn add_missing_columns(c: &Connection, alters: &[&str]) -> Result<()> {
    for sql in alters {
        let mut words = sql.split_whitespace().skip(2);
        let (table, column) = (
            words.next().unwrap_or_default(),
            words.nth(2).unwrap_or_default(),
        );
        let cols = collect(
            c,
            &format!("SELECT name FROM pragma_table_info('{table}')"),
            vec![],
        )
        .await?;
        if !cols.iter().any(|r| text(&r[0]).is_ok_and(|n| n == column)) {
            exec(c, sql, vec![]).await?;
        }
    }
    Ok(())
}
