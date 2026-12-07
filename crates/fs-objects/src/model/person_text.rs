//! `serde` for `Option<PersonRef>` (the type has none). The stored word of a person kind is `PersonArt::word`, read back
//! with `PersonArt::from_word`.
//!
//! Pattern: Adapter — a foreign type (`fs_types::PersonRef`) as `{"id": "...", "art": "..."}`; the `abzug` is not part
//! of an owner and is refused.

use fs_types::{BasicValue as _, PersonArt, PersonRef, Reference};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A person from its two stored words.
pub(crate) fn person_from(id: &str, art: &str) -> Option<PersonRef> {
    Some(PersonRef {
        id: Reference::parse(id).ok()?,
        art: PersonArt::from_word(art)?,
        abzug: None,
    })
}

#[derive(Serialize, Deserialize)]
struct Text {
    id: String,
    art: String,
}

/// `serde(with = "...")` for `Option<PersonRef>`.
pub(crate) mod option {
    use super::{Deserialize, Deserializer, PersonRef, Serializer, Text, person_from};
    use fs_types::BasicValue as _;
    use serde::Serialize as _;

    #[allow(clippy::ref_option)]
    pub(crate) fn serialize<S: Serializer>(p: &Option<PersonRef>, s: S) -> Result<S::Ok, S::Error> {
        match p {
            Some(p) => Text {
                id: p.id.canonical(),
                art: p.art.word().into(),
            }
            .serialize(s),
            None => s.serialize_none(),
        }
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Option<PersonRef>, D::Error> {
        let Some(t) = Option::<Text>::deserialize(d)? else {
            return Ok(None);
        };
        person_from(&t.id, &t.art)
            .map(Some)
            .ok_or_else(|| serde::de::Error::custom("bad person reference"))
    }
}

#[cfg(test)]
mod tests {
    use super::{PersonArt, person_from};

    #[test]
    fn every_stored_word_is_written_and_read_as_itself_and_no_other_word_is_read() {
        let id = "urn:uuid:01927f00-0000-7000-8000-000000000001";
        for word in ["profile", "person", "group", "organization"] {
            let read = person_from(id, word).map(|p| p.art.word());
            assert_eq!(read, Some(word));
        }
        for word in ["machine", "", "Person"] {
            assert_eq!(PersonArt::from_word(word), None, "{word:?}");
            assert!(person_from(id, word).is_none(), "{word:?}");
        }
    }
}
