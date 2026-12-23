//! Row decoding for objects and activities.
//!
//! Pattern: Adapter — database rows to the public model types.

use std::collections::BTreeMap;

use turso::Value;

use super::rows::{int, opt_int, opt_text, text, ts_from_micros};
use fs_kernel_types::ChangeOrigin;

use crate::{Activity, Blob, Envelope, Error, PersonRef, Result, StoredObject, person_from};

/// The owner of a row from its two columns (`None` for the empty marker of an older schema).
fn owner_of(id: &Value, art: &Value) -> Result<Option<PersonRef>> {
    let (id, art) = (text(id)?, text(art)?);
    if id.is_empty() {
        return Ok(None);
    }
    person_from(&id, &art)
        .map(Some)
        .ok_or_else(|| crate::Error::Backend(format!("bad owner {id}")))
}

/// The envelope of a row selected with `OBJECT_COLS`. `Envelope` is `#[non_exhaustive]` (it lives in `fs-object-model`),
/// so it starts from `Envelope::new` and every stored column is set over it.
fn decode_envelope(row: &[Value], get: &dyn Fn(&str) -> Vec<String>) -> Result<Envelope> {
    let mut e = Envelope::new(text(&row[2])?, text(&row[3])?);
    e.id = text(&row[0])?.parse()?;
    e.iri = opt_text(&row[1])?;
    e.context = opt_text(&row[4])?;
    e.attributed_to = opt_text(&row[5])?;
    e.in_reply_to = opt_text(&row[6])?;
    e.describes = opt_text(&row[15])?;
    e.start_time = opt_int(&row[16])?.map(ts_from_micros).transpose()?;
    e.end_time = opt_int(&row[17])?.map(ts_from_micros).transpose()?;
    e.published = ts_from_micros(int(&row[7])?)?;
    e.updated = ts_from_micros(int(&row[8])?)?;
    e.to = get("to");
    e.cc = get("cc");
    e.bto = get("bto");
    e.bcc = get("bcc");
    e.audience = get("audience");
    e.sensitive = serde_json::from_str(&text(&row[14])?)?;
    Ok(e)
}

/// Decode a row selected with `OBJECT_COLS` (without the index fields).
pub(super) fn decode_object(row: &[Value]) -> Result<StoredObject> {
    let addressing: BTreeMap<String, Vec<String>> = serde_json::from_str(&text(&row[13])?)?;
    let get = |k: &str| addressing.get(k).cloned().unwrap_or_default();
    let original = match &row[11] {
        Value::Blob(b) => Some(Blob {
            media_type: opt_text(&row[12])?.unwrap_or_else(|| "application/octet-stream".into()),
            bytes: b.clone(),
        }),
        _ => None,
    };
    Ok(StoredObject {
        envelope: decode_envelope(row, &get)?,
        content_type: text(&row[9])?,
        content: serde_json::from_str(&text(&row[10])?)?,
        original,
        index: BTreeMap::new(),
        owner: owner_of(&row[19], &row[20])?,
        rev: int(&row[21])? as u64,
    })
}

/// Decode a row selected with `ACTIVITY_COLS`.
pub(super) fn decode_activity(r: &[Value]) -> Result<Activity> {
    Ok(Activity {
        id: text(&r[0])?.parse()?,
        kind: text(&r[1])?.parse()?,
        object: text(&r[2])?.parse()?,
        actor: text(&r[3])?,
        at: ts_from_micros(int(&r[4])?)?,
        target: opt_text(&r[5])?.map(|s| s.parse()).transpose()?,
        payload: serde_json::from_str(&text(&r[6])?)?,
        synced: int(&r[7])? != 0,
        owner: owner_of(&r[8], &r[9])?,
        origin: ChangeOrigin::new(None, &text(&r[10])?, &text(&r[11])?, &text(&r[12])?)
            .map_err(|e| Error::Backend(format!("a stored origin is not a clean line: {e}")))?,
        context: opt_text(&r[13])?,
        step: opt_text(&r[14])?,
        unit: opt_text(&r[15])?.map(|s| s.parse()).transpose()?,
        revision: int(&r[16])? as u64,
        command: opt_text(&r[17])?,
    })
}
