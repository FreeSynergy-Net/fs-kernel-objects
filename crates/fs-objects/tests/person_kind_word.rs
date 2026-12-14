//! A person kind is stored as its own word; a stored word this version does not know is refused, never read as a person.
//!
//! The write refusal itself cannot be reached from here: `PersonArt` has no kind without a word today.

#![cfg(feature = "v5")]

use fs_kernel_objects::v5::codec::{art_of, art_word, person_of, person_values, text};
use fs_kernel_types::{BasicValue as _, PersonArt, PersonRef, Reference};

const WORDS: [(PersonArt, &str); 4] = [
    (PersonArt::Profile, "profile"),
    (PersonArt::Person, "person"),
    (PersonArt::Group, "group"),
    (PersonArt::Organization, "organization"),
];

fn someone(art: PersonArt) -> PersonRef {
    PersonRef {
        id: Reference::parse("urn:uuid:01927f00-0000-7000-8000-000000000001").unwrap(),
        art,
        abzug: None,
    }
}

#[test]
fn every_kind_is_stored_as_its_own_word_and_read_back() {
    for (art, word) in WORDS {
        assert_eq!(art_word(art).unwrap(), word);
        let row = person_values(&someone(art)).unwrap().to_vec();
        assert_eq!(row[1], text(word));
        assert_eq!(person_of(&row, 0).unwrap().art, art);
    }
}

#[test]
fn an_unknown_stored_word_is_refused_not_read_as_a_person() {
    let mut row = person_values(&someone(PersonArt::Person)).unwrap().to_vec();
    for word in ["machine", "", "Person"] {
        row[1] = text(word);
        assert!(art_of(word).is_err(), "{word:?}");
        assert!(person_of(&row, 0).is_err(), "{word:?}");
    }
}
