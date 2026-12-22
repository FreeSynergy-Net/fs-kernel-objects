//! `serde` for `Option<PersonRef>` (the type has none) and the stored words of a person kind.
//!
//! Pattern: Adapter — a foreign type (`fs_kernel_types::PersonRef`) as `{"id": "...", "art": "..."}`; the `abzug` is not part
//! of an owner and is refused.

use fs_kernel_types::{BasicValue as _, PersonArt, PersonRef, Reference};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

const ARTS: [(PersonArt, &str); 4] = [
    (PersonArt::Profile, "profile"),
    (PersonArt::Person, "person"),
    (PersonArt::Group, "group"),
    (PersonArt::Organization, "organization"),
];

/// The stored word of a person kind. A kind this version does not know (`PersonArt` is `non_exhaustive`) is refused,
/// never written as another.
pub(crate) fn art_word(a: PersonArt) -> crate::Result<&'static str> {
    Ok(match a {
        PersonArt::Profile => "profile",
        PersonArt::Person => "person",
        PersonArt::Group => "group",
        PersonArt::Organization => "organization",
        _ => {
            return Err(crate::Error::Invalid(
                "person.art: unknown-person-kind".into(),
            ));
        }
    })
}

/// The person kind of a stored word.
pub(crate) fn art_of(word: &str) -> Option<PersonArt> {
    ARTS.iter().find(|(_, w)| *w == word).map(|(x, _)| *x)
}

/// A person from its two stored words.
pub(crate) fn person_from(id: &str, art: &str) -> Option<PersonRef> {
    Some(PersonRef {
        id: Reference::parse(id).ok()?,
        art: art_of(art)?,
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
    use super::{Deserialize, Deserializer, PersonRef, Serializer, Text, art_word, person_from};
    use fs_kernel_types::BasicValue as _;
    use serde::Serialize as _;

    #[allow(clippy::ref_option)]
    pub(crate) fn serialize<S: Serializer>(p: &Option<PersonRef>, s: S) -> Result<S::Ok, S::Error> {
        match p {
            Some(p) => Text {
                id: p.id.canonical(),
                art: art_word(p.art).map_err(serde::ser::Error::custom)?.into(),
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
    use super::{ARTS, art_of, art_word, person_from};

    #[test]
    fn every_stored_word_is_written_and_read_as_itself_and_no_other_word_is_read() {
        for (art, word) in ARTS {
            assert_eq!(art_word(art).unwrap(), word);
            assert_eq!(art_of(word), Some(art));
        }
        let id = "urn:uuid:01927f00-0000-7000-8000-000000000001";
        for word in ["machine", "", "Person"] {
            assert_eq!(art_of(word), None, "{word:?}");
            assert!(person_from(id, word).is_none(), "{word:?}");
        }
    }
}
