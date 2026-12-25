//! The tables of the store itself (registry, step fingerprints, shared object tables) as the reserved domain `fs_`.
//!
//! Pattern: Value Object (const specifications and the own domain built from them).

use super::migrate::Step;
use super::registry::Domain;
use super::spec::{
    Col,
    Logical::{Bool, Int, Text, Utc},
    Table,
};
use super::tables_kind::{
    ACTIVITY_V3, ACTIVITY_WORD, WORDS_AS2, WORDS_OLD, add_stamp_columns, rebuild_activity,
};
use super::tables_more::{
    ALL as OBJECT_TABLES, OBJECT_CONTAINMENT, OBJECT_HOLD, OBJECT_LINK, OBJECT_SHARE, OBJECT_SLOT,
    OBJECT_TRANSLATION,
};

/// The registry's own tables.
pub const FS_DOMAIN: Table = Table {
    name: "fs_domain",
    cols: &[
        Col::req("prefix", Text),
        Col::req("version", Int),
        Col::req("description", Text),
        Col::req("applied", Utc),
    ],
    constraints: &["PRIMARY KEY (prefix)"],
    indexes: &[],
};
/// One row per column of every registered table.
pub const FS_COLUMN: Table = Table {
    name: "fs_column",
    cols: &[
        Col::req("domain", Text),
        Col::req("tbl", Text),
        Col::req("col", Text),
        Col::req("logical", Text),
        Col::req("nullable", Bool),
        Col::req("derived", Bool),
    ],
    constraints: &["PRIMARY KEY (domain, tbl, col)"],
    indexes: &[],
};

/// The fingerprint of every applied step (reordered, inserted or changed steps are found by it).
pub const FS_STEP: Table = Table {
    name: "fs_step",
    cols: &[
        Col::req("domain", Text),
        Col::req("seq", Int),
        Col::req("fingerprint", Text),
    ],
    constraints: &[
        "PRIMARY KEY (domain, seq)",
        "CHECK (length(fingerprint) = 64 AND fingerprint NOT GLOB '*[^0-9a-f]*')",
    ],
    indexes: &[],
};

const N_OWN: usize = OBJECT_TABLES.len() + 3;
const OWN_TABLES: [Table; N_OWN] = {
    let mut t = [FS_DOMAIN; N_OWN];
    let mut i = 0;
    while i < OBJECT_TABLES.len() {
        t[i] = OBJECT_TABLES[i];
        i += 1;
    }
    t[i] = FS_DOMAIN;
    t[i + 1] = FS_COLUMN;
    t[i + 2] = FS_STEP;
    t
};
/// The position of `activity` in the tables of step 1 (step 7 replaces it by [`ACTIVITY_V2`]).
const ACTIVITY_AT: usize = 2;
/// The tables after the last step: those of step 1 (with the new log table), the hold table of step 3 and the word table
/// of step 4 (step 1 stays as it was in v0.0.2, because its fingerprint is stored in every store).
const OWN_ALL: [Table; N_OWN + 7] = {
    let mut t = [FS_DOMAIN; N_OWN + 7];
    let mut i = 0;
    while i < N_OWN {
        t[i] = OWN_TABLES[i];
        i += 1;
    }
    t[ACTIVITY_AT] = ACTIVITY_V3;
    t[N_OWN] = OBJECT_HOLD;
    t[N_OWN + 1] = ACTIVITY_WORD;
    t[N_OWN + 2] = OBJECT_LINK;
    t[N_OWN + 3] = OBJECT_TRANSLATION;
    t[N_OWN + 4] = OBJECT_CONTAINMENT;
    t[N_OWN + 5] = OBJECT_SLOT;
    t[N_OWN + 6] = OBJECT_SHARE;
    t
};
const OWN_STEPS: [Step; 13] = [
    Step::Create(&OWN_TABLES),
    // ADR 0030: the original is never rewritten (only the final delete of the object removes it, by cascade).
    Step::Sql(
        "CREATE TRIGGER object_original_immutable BEFORE UPDATE ON object_original \
         BEGIN SELECT RAISE(ABORT, 'the original is immutable'); END",
    ),
    // v0.0.3, appended: a hold keeps a trashed object past its period (ADR 0073 addendum 2026-11-16).
    Step::Create(&[OBJECT_HOLD]),
    // v0.0.5, appended (ADR 0086 addendum 2026-11-16): the kinds of an activity as a word table ...
    Step::Create(&[ACTIVITY_WORD]),
    // ... the eight kinds of step 1 as built-in words ...
    Step::Sql(WORDS_OLD),
    // ... the five AS2 kinds `Add`, `Remove`, `Join`, `Leave`, `Move` ...
    Step::Sql(WORDS_AS2),
    // ... and the log points at the word table instead of a `CHECK` list.
    Step::Code("activity_kind_words", rebuild_activity),
    // v0.0.9, appended: the links of inline-text values (mentions), one row per link, written with the record.
    Step::Create(&[OBJECT_LINK]),
    // v0.0.10, appended (OV5-5): one language of a text field per row (the language map of a `Line` or `Prose`).
    Step::Create(&[OBJECT_TRANSLATION]),
    // v0.0.11, appended (OV5-2, OV5-3): the stamp of an activity (origin parts, command, run, step) and the revision after the write.
    Step::Code("activity_stamp_columns", add_stamp_columns),
    // v0.0.12, appended: where an object is contained (one container per object, a sparse order key among the siblings).
    Step::Create(&[OBJECT_CONTAINMENT]),
    // v0.0.13, appended: the parts of a composite object, one typed value column per storage kind (text and reference first).
    Step::Create(&[OBJECT_SLOT]),
    // v0.0.14, appended: the person's share choice per part of a composite (data of the record, fail closed).
    Step::Create(&[OBJECT_SHARE]),
];
/// The steps of the store's own domain, in order (a fingerprint test pins the first three).
#[must_use]
pub const fn steps() -> &'static [Step] {
    &OWN_STEPS
}
pub(super) const OWN_DOMAIN: Domain = Domain::new(
    super::registry::OWN,
    "tables of the store itself",
    &OWN_ALL,
    &OWN_STEPS,
);
