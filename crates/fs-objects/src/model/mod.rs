//! Data model: stored object, activity (ADR 0020, 0027, 0030, 0032). The ids and the envelope live in `fs-object-model` and are re-exported here.
//!
//! Pattern: Newtype — typed ids and values; this module only declares and re-exports.

mod activity;
mod object;
mod origin;
mod person_text;
mod store_id;
mod write;

pub(crate) use activity::kind_of;
pub use activity::{Activity, ActivityKind, ChangeSet};
pub use fs_object_model::{ActivityId, DpvCategory, Envelope, ObjectId, Timestamp};
pub use object::{Blob, IndexFields, StoredObject};
pub use origin::{By, Origin};
pub(crate) use person_text::{art_word, person_from};
pub use store_id::StoreId;
pub use write::{FieldClash, Outcome, Recorded, Write};
