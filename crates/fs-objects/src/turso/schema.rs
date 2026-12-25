//! SQL schema (tables and indexes) of the Turso backend.
//!
//! Pattern: none (declarative data) — kept apart so the migration can reuse it.

/// Current schema version (table `schema_version`). 1 = fs-objects 0.1 (no version table), 2 = 0.2/0.3, 3 = unreleased (purge, unlogged marks), 4 = 0.4 (store identity), 5 = owner, revision and origin (this is the SQL version of the v4 file, not the `v5` table layer), 6 = `activities.step_print` (fingerprint of the request behind a step), 7 = `activities.command` (the key of the command behind the head of a unit), 8 = `activities.owner_seq` (the number of a row in its owner's log, gap-free per owner) and the table `activity_counters` (the high-water mark of each owner's numbers), 9 = the table `shared_objects` (objects that were ever shared; every object that exists at the migration counts as shared).
pub const SCHEMA_VERSION: i64 = 9;

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS schema_version (version INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS objects (
    id TEXT PRIMARY KEY,
    iri TEXT,
    type TEXT NOT NULL,
    name TEXT NOT NULL,
    context TEXT,
    attributed_to TEXT,
    in_reply_to TEXT,
    published INTEGER NOT NULL,
    updated INTEGER NOT NULL,
    content_type TEXT NOT NULL,
    content TEXT NOT NULL,
    original BLOB,
    original_type TEXT,
    addressing TEXT NOT NULL,
    sensitive TEXT NOT NULL,
    describes TEXT,
    start_time INTEGER,
    end_time INTEGER,
    name_sort TEXT NOT NULL DEFAULT '',
    owner_id TEXT NOT NULL DEFAULT '',
    owner_art TEXT NOT NULL DEFAULT '',
    rev INTEGER NOT NULL DEFAULT 1
);
CREATE TABLE IF NOT EXISTS activities (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    object_id TEXT NOT NULL,
    actor TEXT NOT NULL,
    at INTEGER NOT NULL,
    target TEXT,
    payload TEXT NOT NULL,
    synced INTEGER NOT NULL DEFAULT 0,
    redacted INTEGER NOT NULL DEFAULT 0,
    owner_id TEXT NOT NULL DEFAULT '',
    owner_art TEXT NOT NULL DEFAULT '',
    origin_program TEXT NOT NULL DEFAULT '',
    origin_instance TEXT NOT NULL DEFAULT '',
    origin_device TEXT NOT NULL DEFAULT '',
    context TEXT,
    step TEXT,
    unit TEXT,
    revision INTEGER NOT NULL DEFAULT 0,
    step_print TEXT,
    command TEXT,
    owner_seq INTEGER
);
CREATE TABLE IF NOT EXISTS activity_counters (
    owner_id TEXT NOT NULL,
    owner_art TEXT NOT NULL,
    high INTEGER NOT NULL,
    PRIMARY KEY (owner_id, owner_art)
);
CREATE TABLE IF NOT EXISTS unlogged_ids (object_id TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS purged_objects (object_id TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS shared_objects (object_id TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS index_fields (
    object_id TEXT NOT NULL,
    key TEXT NOT NULL,
    value TEXT NOT NULL,
    value_norm TEXT NOT NULL DEFAULT ''
);
";

/// Tables added in version 3 (also run by the migration from 1 and 2).
pub(super) const V3_TABLES: &str = "
CREATE TABLE IF NOT EXISTS unlogged_ids (object_id TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS purged_objects (object_id TEXT PRIMARY KEY);
";

/// Column added to `activities` in version 3 (the migration from 1 and 2 runs it).
pub(super) const V3_ALTER: &str =
    "ALTER TABLE activities ADD COLUMN redacted INTEGER NOT NULL DEFAULT 0;";

/// Indexes (all `IF NOT EXISTS`; run after the tables/columns exist, also by the migration).
pub(super) const INDEXES: &str = "
CREATE INDEX IF NOT EXISTS objects_type ON objects (type, updated);
CREATE INDEX IF NOT EXISTS objects_context ON objects (context);
CREATE INDEX IF NOT EXISTS objects_attributed ON objects (attributed_to);
CREATE INDEX IF NOT EXISTS objects_name_sort ON objects (name_sort);
CREATE INDEX IF NOT EXISTS objects_start ON objects (start_time);
CREATE INDEX IF NOT EXISTS objects_end ON objects (end_time);
CREATE INDEX IF NOT EXISTS objects_describes ON objects (describes);
CREATE INDEX IF NOT EXISTS activities_actor ON activities (actor, id);
CREATE INDEX IF NOT EXISTS activities_object ON activities (object_id, id);
CREATE INDEX IF NOT EXISTS activities_synced ON activities (synced, id);
CREATE INDEX IF NOT EXISTS index_fields_kv ON index_fields (key, value);
CREATE INDEX IF NOT EXISTS index_fields_obj ON index_fields (object_id);
CREATE UNIQUE INDEX IF NOT EXISTS activities_step ON activities (context, step) WHERE step IS NOT NULL;
CREATE INDEX IF NOT EXISTS activities_program ON activities (origin_program, id) WHERE unit IS NULL;
CREATE INDEX IF NOT EXISTS activities_unit ON activities (unit);
CREATE UNIQUE INDEX IF NOT EXISTS activities_owner_seq ON activities (owner_id, owner_art, owner_seq) WHERE owner_seq IS NOT NULL;
";

/// Column list of `objects`, in the order [`super::codec::decode_object`] expects.
pub(super) const OBJECT_COLS: &str = "id, iri, type, name, context, attributed_to, in_reply_to, published, updated, \
                           content_type, content, original, original_type, addressing, sensitive, \
                           describes, start_time, end_time, name_sort, owner_id, owner_art, rev";

/// Column list of `activities`, in the order [`super::codec::decode_activity`] expects.
pub(super) const ACTIVITY_COLS: &str = "id, kind, object_id, actor, at, target, payload, synced, \
                           owner_id, owner_art, origin_program, origin_instance, origin_device, context, step, unit, revision, command";

/// Columns added to `objects` and `activities` in version 5 (run by the migration from 4 and older), one statement
/// each: the engine adds one column per `ALTER`.
pub(super) const V5_ALTER: [&str; 12] = [
    "ALTER TABLE objects ADD COLUMN owner_id TEXT NOT NULL DEFAULT ''",
    "ALTER TABLE objects ADD COLUMN owner_art TEXT NOT NULL DEFAULT ''",
    "ALTER TABLE objects ADD COLUMN rev INTEGER NOT NULL DEFAULT 1",
    "ALTER TABLE activities ADD COLUMN owner_id TEXT NOT NULL DEFAULT ''",
    "ALTER TABLE activities ADD COLUMN owner_art TEXT NOT NULL DEFAULT ''",
    "ALTER TABLE activities ADD COLUMN origin_program TEXT NOT NULL DEFAULT ''",
    "ALTER TABLE activities ADD COLUMN origin_instance TEXT NOT NULL DEFAULT ''",
    "ALTER TABLE activities ADD COLUMN origin_device TEXT NOT NULL DEFAULT ''",
    "ALTER TABLE activities ADD COLUMN context TEXT",
    "ALTER TABLE activities ADD COLUMN step TEXT",
    "ALTER TABLE activities ADD COLUMN unit TEXT",
    "ALTER TABLE activities ADD COLUMN revision INTEGER NOT NULL DEFAULT 0",
];

/// Column added to `activities` in version 6 (run by the migration from 5 and older): the fingerprint of the request
/// behind the step, only on the head of a unit; NULL on older rows (a repetition as before).
pub(super) const V6_ALTER: [&str; 1] = ["ALTER TABLE activities ADD COLUMN step_print TEXT"];

/// Column added to `activities` in version 7 (run by the migration from 6 and older): the key of the command behind the HEAD of a unit
/// (what the host's `command_of` answers for a revert); NULL on older rows and on the other members of a unit.
pub(super) const V7_ALTER: [&str; 1] = ["ALTER TABLE activities ADD COLUMN command TEXT"];

/// Column and table added in version 8 (run by the migration from 7 and older).
pub(super) const V8_ALTER: [&str; 1] = ["ALTER TABLE activities ADD COLUMN owner_seq INTEGER"];

/// The table of version 8: per owner, the highest number ever given; raised in the transaction of the insert and never lowered.
pub(super) const V8_TABLES: &str = "
CREATE TABLE IF NOT EXISTS activity_counters (
    owner_id TEXT NOT NULL,
    owner_art TEXT NOT NULL,
    high INTEGER NOT NULL,
    PRIMARY KEY (owner_id, owner_art)
);
";

/// The table of version 9: the objects that were ever shared (set by the store, never cleared).
pub(super) const V9_TABLES: &str = "
CREATE TABLE IF NOT EXISTS shared_objects (object_id TEXT PRIMARY KEY);
";
