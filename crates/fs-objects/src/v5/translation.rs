//! OV5-5: one language of a text field (`Line`, `Prose`), one row. A change in one language writes one row and leaves the others
//! untouched by construction; the activity keeps the old and new value of that language only (`row_key` = the language).
//!
//! Pattern: Repository over the side table `object_translation`, as a transaction script on the caller's `Conn` (so it belongs to the
//! caller's unit). The AS2 language map is the import/export form at the boundary, never the storage. Deviation: none.

use fs_kernel_types::{BasicValue, Language, ObjectId};
use turso::Value;

use super::codec::{get_text, id_value, invalid, text};
use super::conn::Conn;
use super::error::Result;
use super::log::FieldChange;
use super::log_codec::LogValue;
use super::tables_more::OBJECT_TRANSLATION;

/// The key of the text that has no language tag.
pub const UNTAGGED: &str = "und";

/// The key of a language tag: BCP 47 in its canonical case (`de-CH`, never `DE-ch`), `und` for no tag.
///
/// # Errors
/// `Invalid` when the tag is not a well-formed BCP 47 tag.
pub fn key(tag: &str) -> Result<String> {
    let t = tag.trim();
    if t.eq_ignore_ascii_case(UNTAGGED) {
        return Ok(UNTAGGED.to_owned());
    }
    Language::parse(t)
        .map(|l| l.canonical())
        .map_err(|_| invalid("object_translation.language", "not a language tag"))
}

fn change(field: &str, language: &str, old: Option<String>, new: Option<&str>) -> FieldChange {
    FieldChange {
        field: field.to_owned(),
        row_key: Some(language.to_owned()),
        old: old.map(LogValue::Text),
        new: new.map(|v| LogValue::Text(v.to_owned())),
    }
}

/// The text of one language, if there is one.
///
/// # Errors
/// `Invalid` for a bad tag; the engine's error.
pub async fn get(
    c: &Conn<'_>,
    object: ObjectId,
    field: &str,
    language: &str,
) -> Result<Option<String>> {
    let language = key(language)?;
    let rows = c
        .query(
            "SELECT value FROM object_translation WHERE object = ? AND field = ? AND language = ?",
            vec![id_value(object), text(field), text(&language)],
        )
        .await?;
    rows.first().map(|r| get_text(r, 0)).transpose()
}

/// Every language of a field, sorted by language key.
///
/// # Errors
/// The engine's error.
pub async fn all(c: &Conn<'_>, object: ObjectId, field: &str) -> Result<Vec<(String, String)>> {
    let rows = c
        .query(
            "SELECT language, value FROM object_translation WHERE object = ? AND field = ? ORDER BY language",
            vec![id_value(object), text(field)],
        )
        .await?;
    rows.iter()
        .map(|r| Ok((get_text(r, 0)?, get_text(r, 1)?)))
        .collect()
}

/// Sets one language and answers the field change for the activity (old value and new value of that language).
///
/// # Errors
/// `Invalid` for a bad tag; the engine's error (an unknown object is refused by the foreign key).
pub async fn set(
    c: &Conn<'_>,
    object: ObjectId,
    field: &str,
    language: &str,
    value: &str,
) -> Result<FieldChange> {
    let language = key(language)?;
    let old = get(c, object, field, &language).await?;
    c.upsert(
        &OBJECT_TRANSLATION,
        &["object", "field", "language"],
        vec![
            id_value(object),
            text(field),
            text(&language),
            Value::Text(value.to_owned()),
        ],
    )
    .await?;
    Ok(change(field, &language, old, Some(value)))
}

/// Removes one language; the field change, or `None` when there was nothing.
///
/// # Errors
/// `Invalid` for a bad tag; the engine's error.
pub async fn remove(
    c: &Conn<'_>,
    object: ObjectId,
    field: &str,
    language: &str,
) -> Result<Option<FieldChange>> {
    let language = key(language)?;
    let Some(old) = get(c, object, field, &language).await? else {
        return Ok(None);
    };
    c.exec(
        "DELETE FROM object_translation WHERE object = ? AND field = ? AND language = ?",
        vec![id_value(object), text(field), text(&language)],
    )
    .await?;
    Ok(Some(change(field, &language, Some(old), None)))
}
