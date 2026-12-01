//! [`ModelError`]: why a value of the object model was refused.
//!
//! Pattern: Error enum (plain, hand-written `Display`) — the model has no store, so it has its own small error;
//! `fs-objects` converts it into its `Error::Invalid` (`From`), so callers of the store change nothing.

use std::fmt;

/// A value of the object model was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ModelError {
    /// The input is not a valid id (not a UUID, or not version 7).
    Invalid(String),
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(why) => write!(f, "invalid input: {why}"),
        }
    }
}

impl std::error::Error for ModelError {}

/// Result alias of the object model.
pub type Result<T> = std::result::Result<T, ModelError>;
