//! A store that is closed until it is opened with its key, and closed again on demand.
//!
//! Pattern: Decorator + State (`SealedStore` holds no store while sealed and answers [`crate::Error::Sealed`] to every call; opening
//! takes the start lock, asks a [`crate::KeyProvider`] for the key and opens the Turso file encrypted). The generic part of "open an
//! encrypted file of ours" lives here once: the start lock, the refusals of a file that is not ours to open (no key, wrong key, plain
//! file, busy, missing, I/O, engine), and the closed state. What is specific to one user (a vault's identity, its tables, its value
//! seal) stays with that user.
//!
//! Boundary: a sealed store says nothing about its content: no count, no name, no identity (the identity is read from the file, and the
//! file is closed). Deviation: none.

mod error;
mod forward;
mod lock;
mod plain;
mod store;

#[cfg(test)]
mod in_flight;

pub use self::error::SealedError;
pub use self::lock::{DEFAULT_WAIT, StartLock, lock_path};
pub use self::store::{Create, SealedStore};
