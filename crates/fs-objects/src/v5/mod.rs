//! The v5 typed-table layer (`docs/v5-draft.md`): what every program needs before it has a table of its own.
//!
//! Pattern: Facade over a small registry: a program reports its table family ([`Domain`]: prefix, schema version as
//! the number of steps, ordered migration [`Step`]s) and gets a [`Store`] with a transaction guard ([`Conn`]),
//! `UUIDv7` ids ([`new_id`]), typed rows ([`Table`]) and the shared tables ([`tables`], [`tables_more`]). Step L1 of the
//! lift from `fs-calendar-local`; step L2 adds the envelope (revision, trash, final delete), the typed log, original and
//! origin, the file store port and the period run. Types come from `fs-kernel-types`
//! (draft rule R13); the v4 API of this crate is untouched.

#![allow(clippy::many_single_char_names)]

pub mod check;
mod checksum;
pub mod codec;
pub mod column_kind;
pub mod conn;
pub mod containment;
mod disk_files;
pub mod envelope;
pub mod envelope_trash;
pub mod error;
pub mod existing;
pub mod feed;
pub mod files;
pub mod hold;
pub mod id;
pub mod inspect;
pub mod kit;
pub mod links;
pub mod log;
pub mod log_codec;
pub mod migrate;
mod no_follow;
pub mod original;
pub mod own;
mod private_dir;
pub mod purge;
pub mod read;
pub mod registry;
pub mod registry_rows;
pub mod schema;
pub mod setting;
pub mod shares;
pub mod slots;
pub mod spec;
pub mod stamp;
pub mod store;
pub mod tables;
pub mod tables_kind;
pub mod tables_more;
pub mod translation;
pub mod typed;
pub mod undo;
pub mod unit;

pub use conn::Conn;
pub use disk_files::DiskFiles;
pub use error::{Error, Result};
pub use existing::{Existing, ExistingEncrypted, set_aside};
pub use id::{new_id, new_id_above};
pub use inspect::Inspect;
pub use migrate::Step;
pub use purge::Expiry;
pub use read::{Cursor, Listed, Page, Pointer, Sight, list, referencing};
pub use registry::{Child, Domain};
pub use spec::{Col, Logical, Table};
pub use stamp::Stamp;
pub use store::Store;
pub use unit::{Put, RowWrite, Unit, put_and_log};
