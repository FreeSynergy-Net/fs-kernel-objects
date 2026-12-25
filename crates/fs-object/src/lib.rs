//! `fs-object`: the data types of the FreeSynergy object model, without a store.
//!
//! The ids ([`ObjectId`], [`ActivityId`], `UUIDv7`, ADR 0027) and the ActivityStreams 2.0 [`Envelope`]
//! (ADR 0020). Programs and wire crates that only name an object (for example `fs-rpc`) depend on this crate and
//! pull in no database, no runtime. The store itself is `fs-objects`, which uses these types and does not re-export them.
//!
//! The object contract (additive since 0.7.1): a [`Kind`] brings a name, a version and a built-in check; an [`Object`]
//! is made only through [`Object::make`] (or read back through [`Object::restore_from`] and serde, which run the
//! check again), and the record words ([`Word`]: create, change, delete, restore, purge) are inherent methods of
//! `Object` that return a [`WritePlan`] and touch no store. The check is sealed by a [`CheckToken`] that only the
//! contract can build. The rules of rights, sight, history and lock are sealed parts that arrive in later steps.
//!
//! Pattern: Newtype + plain data for the ids and the envelope; Smart constructor + sealed Template method for the
//! contract (a kind implements the check, only the contract calls it).

#![deny(missing_docs)]
#![warn(clippy::pedantic)]
#![allow(
    clippy::must_use_candidate,
    clippy::missing_errors_doc,
    clippy::module_name_repetitions
)]

mod composite;
mod declaration;
mod envelope;
mod error;
mod ids;
mod kind;
mod marking;
mod object;
mod revision;
mod words;

pub use composite::{
    Composite, CompositeError, CompositeKind, Held, SlotError, SlotSpec, Slots,
    at_least_as_strict_as_its_slots,
};
pub use declaration::{
    AiCeiling, Declaration, RoleName, Share, Sight, SlotRule, Widens, declaration_of,
};
pub use envelope::{DpvCategory, Envelope, Timestamp};
pub use error::{ModelError, Result};
pub use ids::{ActivityId, ObjectId};
pub use kind::{CheckToken, Declared, Kind};
pub use marking::Marking;
pub use object::{Object, Planned};
pub use revision::Revision;
pub use words::{MakeError, Refusal, Refused, Word, WordError, WritePlan};
