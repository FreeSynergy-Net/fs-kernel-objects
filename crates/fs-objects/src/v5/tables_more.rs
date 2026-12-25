//! The tables of fs-objects v5 that every program uses, part 2: log bookkeeping, meta, original and origin.
//!
//! Pattern: Value Object (const table specifications).

use super::spec::{
    Col,
    Logical::{Blob, Bool, FreeText, Int, Iri, Local, Ref, Text, Utc},
    Table,
};
use super::tables::{ACTIVITY, ACTIVITY_CHANGE, OBJECTS, SETTING};

/// Ids whose log was purged (ADR 0029, as v4); no FK: the object may live on or be gone.
pub const PURGED_OBJECTS: Table = id_table("purged_objects");
/// Ids whose writes are not logged (as v4).
pub const UNLOGGED_IDS: Table = id_table("unlogged_ids");
const ID_COLS: &[Col] = &[Col::req("object_id", Ref)];
const ID_KEY: &[&str] = &["PRIMARY KEY (object_id)"];
const fn id_table(name: &'static str) -> Table {
    Table {
        name,
        cols: ID_COLS,
        constraints: ID_KEY,
        indexes: &[],
    }
}

/// Scalar store values: `store_id`, `activity_high` (the last activity id, so ids stay monotonic).
pub const META: Table = Table {
    name: "meta",
    cols: &[Col::req("key", Text), Col::req("value", Text)],
    constraints: &["PRIMARY KEY (key)"],
    indexes: &[],
};

/// Channel names a program may use for `object_origin.channel` (a domain lists its own, general names, in
/// `Domain::channels`; a channel is no calendar thing: `carddav` for people, `caldav` for calendar are the program's).
pub const COMMON_CHANNELS: &[&str] = &["file", "import", "subscription", "sync", "manual", "hub"];
const FK_OBJECT: &str = "FOREIGN KEY (object) REFERENCES objects(id) ON DELETE CASCADE";
const HEX: &str = "CHECK (length(sha256) = 64 AND sha256 NOT GLOB '*[^0-9a-f]*')";

/// The received file as it came (ADR 0030, immutable after insert); the one BLOB of the store (ADR 0086 item 4).
pub const OBJECT_ORIGINAL: Table = Table {
    name: "object_original",
    cols: &[
        Col::req("object", Ref),
        Col::req("media_type", Text),
        Col::req("bytes", Blob),
        Col::req("sha256", Text),
        Col::req("received", Utc),
        Col::opt("keep_until", Utc),
    ],
    constraints: &["PRIMARY KEY (object)", FK_OBJECT, HEX],
    indexes: &[],
};

/// Where an imported object came from. "Unchanged since import" is computed: `objects.rev = rev_at_import`.
pub const OBJECT_ORIGIN: Table = Table {
    name: "object_origin",
    cols: &[
        Col::req("object", Ref),
        Col::req("channel", Text),
        Col::req("source", Iri),
        Col::req("media_type", Text),
        Col::req("foreign_uid", Text),
        Col::opt("foreign_recurrence_id", Local),
        Col::opt("foreign_etag", Text),
        Col::opt("prod_id", Text),
        Col::req("imported", Utc),
        Col::req("importer", Text),
        Col::req("rev_at_import", Int),
        Col::opt("original_iri", Iri),
        Col::opt("original_sha256", Text),
        Col::opt("original_media_type", Text),
    ],
    constraints: &[
        "PRIMARY KEY (object)",
        FK_OBJECT,
        "CHECK ((original_iri IS NULL) = (original_sha256 IS NULL) AND (original_iri IS NULL) = (original_media_type IS NULL))",
    ],
    indexes: &[],
};

/// A hold on an object: the trash period does not end it while the hold lasts (`until` empty = never released). Created
/// by its own, later step of the store's domain (v0.0.3); not part of [`ALL`], which is step 1 and stays as it was.
pub const OBJECT_HOLD: Table = Table {
    name: "object_hold",
    cols: &[Col::req("object", Ref), Col::opt("until", Utc)],
    constraints: &["PRIMARY KEY (object)", FK_OBJECT],
    indexes: &[],
};

/// One link of a record value: the record `object` holds, in its property `property` (value number `seq`), a mention of
/// the record at `address` (`freesynergy://<site>/<module>?id=<id>`, the canonical text of a `RecordAddress`, written at
/// this edge only). The rows are derived from the value and written in the same transaction as the record, so they
/// never differ from it; the final delete of the record removes them by cascade. Created by step 8 (v0.0.9); not part of
/// [`ALL`].
pub const OBJECT_LINK: Table = Table {
    name: "object_link",
    cols: &[
        Col::req("object", Ref),
        Col::req("property", Text),
        Col::req("seq", Int),
        Col::req("address", Iri),
        Col::req("kind", Text),
        Col::opt("relative_to", Text),
        Col::req("main", Bool),
    ],
    constraints: &["PRIMARY KEY (object, property, seq)", FK_OBJECT],
    indexes: &["CREATE INDEX IF NOT EXISTS object_link_address ON object_link (address, property)"],
};

/// One language of one text field of a record (`Line` = AS2 `nameMap`, `Prose` = `contentMap`): one row per (record, field, language), so
/// a change in one language writes one row and leaves the others untouched. `language` is a BCP 47 tag in its canonical case, `und` for
/// the untagged text. The rows follow their record: trash keeps them, the final delete removes them by cascade. Created by step 9; not
/// part of [`ALL`].
pub const OBJECT_TRANSLATION: Table = Table {
    name: "object_translation",
    cols: &[
        Col::req("object", Ref),
        Col::req("field", Text),
        Col::req("language", Text),
        Col::req("value", FreeText),
    ],
    constraints: &["PRIMARY KEY (object, field, language)", FK_OBJECT],
    indexes: &[
        "CREATE INDEX IF NOT EXISTS object_translation_language ON object_translation (language, field)",
    ],
};

/// The tables of step 1, in creation order (parents first).
pub const ALL: [Table; 9] = [
    SETTING,
    OBJECTS,
    ACTIVITY,
    ACTIVITY_CHANGE,
    PURGED_OBJECTS,
    UNLOGGED_IDS,
    META,
    OBJECT_ORIGINAL,
    OBJECT_ORIGIN,
];

/// Where an object is contained ("contained in"): one row per CONTAINED object, so `child` as the primary key IS the rule "exactly one
/// container". `parent` is the container (no row, or `parent` NULL = at the top). `order_key` is the sparse order key among the siblings
/// (a fractional index in lower-case hex: inserting between two siblings writes one row, never renumbers). The row follows its child: the
/// final delete of the child removes it by cascade; a container that still holds rows is not deleted (checked by the store). Created by
/// step 11; not part of [`ALL`].
pub const OBJECT_CONTAINMENT: Table = Table {
    name: "object_containment",
    cols: &[
        Col::req("child", Ref),
        Col::opt("parent", Ref),
        Col::req("order_key", Text),
    ],
    constraints: &[
        "PRIMARY KEY (child)",
        "FOREIGN KEY (child) REFERENCES objects(id) ON DELETE CASCADE",
        "FOREIGN KEY (parent) REFERENCES objects(id)",
        "CHECK (parent IS NULL OR parent <> child)",
    ],
    indexes: &[
        "CREATE INDEX IF NOT EXISTS object_containment_parent ON object_containment (parent, order_key, child)",
    ],
};

/// The parts of a composite object, one row per value: the slot, the leaf kind (name and version) and ONE value column, fixed by the
/// declared storage kind of the leaf, never guessed from the value (`value_text` for a leaf whose storage is text, `value_ref` with
/// `value_ref_kind` for a reference to another object; whole number, decimal, instant and flag columns are ADDED when the first leaf
/// that needs one arrives, which needs no migration). `ord` keeps the order of the parts across slots, `seq` the order inside a slot.
/// The canonical text of the whole is computed from these rows and never stored. The rows follow their object: the final delete
/// removes them by cascade. A reference has no foreign key: the target may be gone, and the slot then reads as gone. Created by step 12;
/// not part of [`ALL`].
pub const OBJECT_SLOT: Table = Table {
    name: "object_slot",
    cols: &[
        Col::req("object", Ref),
        Col::req("slot", Text),
        Col::req("seq", Int),
        Col::req("ord", Int),
        Col::req("kind", Text),
        Col::req("kind_version", Int),
        Col::opt("value_text", Text),
        Col::opt("value_ref", Ref),
        Col::opt("value_ref_kind", Text),
    ],
    constraints: &[
        "PRIMARY KEY (object, slot, seq)",
        FK_OBJECT,
        "CHECK ((value_text IS NULL) <> (value_ref IS NULL))",
        "CHECK ((value_ref IS NULL) = (value_ref_kind IS NULL))",
    ],
    indexes: &[
        "CREATE INDEX IF NOT EXISTS object_slot_ord ON object_slot (object, ord)",
        "CREATE INDEX IF NOT EXISTS object_slot_ref ON object_slot (value_ref)",
    ],
};

/// The person's share choices per part of a composite: one row per (object, slot, seq) with the flag. DATA of the record that the door
/// reads; the kind only declares what MAY be shared, so a `Never` slot is refused by the contract before a row is written. No row = not
/// shared (fail closed). The rows follow their object: the final delete removes them by cascade. Created by step 13; not part of [`ALL`].
pub const OBJECT_SHARE: Table = Table {
    name: "object_share",
    cols: &[
        Col::req("object", Ref),
        Col::req("slot", Text),
        Col::req("seq", Int),
        Col::req("shared", Bool),
    ],
    constraints: &["PRIMARY KEY (object, slot, seq)", FK_OBJECT],
    indexes: &[],
};
