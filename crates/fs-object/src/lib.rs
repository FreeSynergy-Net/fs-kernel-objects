//! `fs-object`: the data types of the FreeSynergy object model, without a store.
//!
//! The ids ([`ObjectId`], [`ActivityId`], `UUIDv7`, ADR 0027) and the ActivityStreams 2.0 [`Envelope`]
//! (ADR 0020). Programs and wire crates that only name an object (for example `fs-rpc`) depend on this crate and
//! pull in no database, no runtime. The store itself is `fs-objects`, which uses these types and does not re-export them.
//!
//! Pattern: Newtype + plain data — typed ids and one plain AS2 data type; the crate holds no behaviour beyond
//! constructing and parsing them (the Facade of the store lives in `fs-objects`).

#![deny(missing_docs)]
#![warn(clippy::pedantic)]
#![allow(
    clippy::must_use_candidate,
    clippy::missing_errors_doc,
    clippy::module_name_repetitions
)]

mod envelope;
mod error;
mod ids;

pub use envelope::{DpvCategory, Envelope, Timestamp};
pub use error::{ModelError, Result};
pub use ids::{ActivityId, ObjectId};
