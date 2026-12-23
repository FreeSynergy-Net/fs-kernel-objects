//! The wire shape of an activity's origin: three plain texts (an empty text = not said), exactly what the old `Origin` wrote. The person of a
//! `ChangeOrigin` is NOT written here (the activity names its owner in its own field).
//!
//! Pattern: Adapter (serde `with` module over a value type that has no serde of its own).

use fs_kernel_types::ChangeOrigin;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Serialize, Deserialize, Default)]
struct Wire {
    #[serde(default)]
    program: String,
    #[serde(default)]
    instance: String,
    #[serde(default)]
    device: String,
}

/// Writes the three parts.
///
/// # Errors
/// The serializer's.
pub fn serialize<S: Serializer>(o: &ChangeOrigin, s: S) -> Result<S::Ok, S::Error> {
    Wire {
        program: o.program().unwrap_or_default().to_owned(),
        instance: o.instance().unwrap_or_default().to_owned(),
        device: o.device().unwrap_or_default().to_owned(),
    }
    .serialize(s)
}

/// Reads the three parts (each is parsed once: a part that is not one clean line is an error).
///
/// # Errors
/// The deserializer's, or a part that is not a clean line.
pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<ChangeOrigin, D::Error> {
    let w = Wire::deserialize(d)?;
    ChangeOrigin::new(None, &w.program, &w.instance, &w.device).map_err(serde::de::Error::custom)
}
