//! Activity-log entries: [`ActivityKind`], [`Activity`] and the [`ChangeSet`] payload.
//!
//! Pattern: Command (data side) — a state-changing activity carries `before`/`after` images, so
//! it can be applied (hub sync) and inverted (undo) without replaying anything.

use serde::{Deserialize, Serialize};

use fs_types::PersonRef;

use super::person_text;
use crate::{ActivityId, Error, ObjectId, Origin, Result, StoredObject, Timestamp};

/// AS2 activity kinds recorded in the log (ADR 0020): the one list of `fs-types`.
pub use fs_types::ActivityKind;

/// A stored word read back; a refusal names the word.
pub(crate) fn kind_of(word: &str) -> Result<ActivityKind> {
    word.parse()
        .map_err(|_| Error::Invalid(format!("unknown activity kind {word}")))
}

/// One append-only log entry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Activity {
    /// Log id (`UUIDv7`, strictly increasing per store).
    pub id: ActivityId,
    /// What happened.
    pub kind: ActivityKind,
    /// The object this activity is about.
    pub object: ObjectId,
    /// IRI/identifier of the acting person/program.
    pub actor: String,
    /// When it was written.
    pub at: Timestamp,
    /// For `Undo`: the activity that is reverted (redo = `Undo` of an `Undo`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<ActivityId>,
    /// State-changing kinds carry a [`ChangeSet`] (before/after images);
    /// log-only kinds carry whatever the caller supplies.
    pub payload: serde_json::Value,
    /// Handed to / acknowledged by the hub (see `Store::mark_synced`).
    pub synced: bool,
    /// Whose store this belongs to (`None` only for rows an older schema wrote without one).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "person_text::option"
    )]
    pub owner: Option<PersonRef>,
    /// Where the change comes from (empty for rows written without `write_by`).
    #[serde(default)]
    pub origin: Origin,
    /// The run of `step`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    /// The step inside `context` (only on the head of a unit).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    /// The head activity of the unit this one belongs to (`None` on a head).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<ActivityId>,
    /// `objects.rev` of the object after this activity (0 for log-only entries).
    #[serde(default)]
    pub revision: u64,
}

impl Activity {
    /// True if the entry was written without images because its object's log was purged (ADR 0029). The
    /// payload is `{"redacted":true,"before":"redacted","after":"redacted"}`: the strings make an older reader,
    /// which expects objects or null, fail instead of reading a deletion. Whoever applies
    /// the log must **not** read this as a deletion: skip the entry and fetch the object's current copy.
    pub fn is_redacted(&self) -> bool {
        self.payload.get("redacted") == Some(&serde_json::Value::Bool(true))
    }

    /// Parse the payload as before/after images (state-changing kinds).
    ///
    /// A redacted entry (see [`Activity::is_redacted`]) has no images: this returns `Error::Invalid`
    /// instead of a `ChangeSet` with `after == None`, which a reader would take for a deletion.
    pub fn change_set(&self) -> Result<ChangeSet> {
        if self.is_redacted() {
            return Err(Error::Invalid(
                "activity is redacted: it has no before/after images".into(),
            ));
        }
        Ok(serde_json::from_value(self.payload.clone())?)
    }
}

/// Before/after images of an object change. This is the object-level unit the
/// hub needs for sync (`after`) and the unit undo/redo works on.
///
/// The immutable `original` is included only when the change creates or
/// removes the object (it is never rewritten, ADR 0030, so repeating it in
/// every update would only waste space).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeSet {
    /// Image before the change (`None` for creation).
    pub before: Option<StoredObject>,
    /// Image after the change (`None` for deletion).
    pub after: Option<StoredObject>,
}

impl ChangeSet {
    pub(crate) fn new(before: Option<StoredObject>, after: Option<StoredObject>) -> Self {
        let (mut before, mut after) = (before, after);
        if before.is_some() && after.is_some() {
            if let Some(b) = before.as_mut() {
                b.original = None;
            }
            if let Some(a) = after.as_mut() {
                a.original = None;
            }
        }
        Self { before, after }
    }
}
