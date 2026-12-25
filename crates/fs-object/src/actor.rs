//! [`ActorId`]: the typed id of who acted. Two spellings of one id can never be compared as two strings.
//!
//! Pattern: Newtype + smart constructor. It is the canonical `urn:uuid:` text of a UUID: parsed once at the edge (any case, with or
//! without the `urn:uuid:` prefix), stored and shown in one spelling.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ModelError;

macro_rules! urn_id {
    ($(#[$m:meta])* $name:ident) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(Uuid);

        impl $name {
            /// The id of this UUID.
            pub fn from_uuid(uuid: Uuid) -> Self {
                Self(uuid)
            }

            /// The underlying UUID.
            pub fn as_uuid(&self) -> Uuid {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "urn:uuid:{}", self.0.hyphenated())
            }
        }

        impl FromStr for $name {
            type Err = ModelError;
            fn from_str(text: &str) -> Result<Self, ModelError> {
                let bare = text.strip_prefix("urn:uuid:").unwrap_or(text);
                let uuid = Uuid::parse_str(bare)
                    .map_err(|_| ModelError::Invalid(format!("`{text}` is no `urn:uuid:` id")))?;
                // the nil id names nobody: an unset field must never read as an actor
                if uuid.is_nil() {
                    return Err(ModelError::Invalid("the nil id names no actor".to_owned()));
                }
                Ok(Self(uuid))
            }
        }

        impl Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.collect_str(self)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                String::deserialize(d)?.parse().map_err(serde::de::Error::custom)
            }
        }
    };
}

urn_id!(
    /// Who acted (a person, an AI seat, a bot): the canonical `urn:uuid:` id of the actor.
    ActorId
);
