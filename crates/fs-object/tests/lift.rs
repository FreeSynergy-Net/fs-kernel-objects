//! Lift and put back: the decision of a put-back, the AI proposal and its human accept, and the round trip of a lens.

use fs_object::{
    Acting, Annotation, BlockDigest, BlockParts, Lens, Lift, Motivation, ObjectId, PutBack,
    PutBackError, block_digest, round_trip_holds,
};

fn home() -> ObjectId {
    "01927f00-0000-7000-8000-000000000001".parse().unwrap()
}

fn digest(text: &str) -> BlockDigest {
    block_digest(&BlockParts {
        id: "b1",
        kind: "paragraph",
        attributes: &[],
        text,
    })
    .unwrap()
}

fn lifted(text: &str) -> Lift {
    Lift::new(home(), "b1", digest(text), "person-a")
}

#[test]
fn a_person_puts_a_block_back_when_nothing_changed() {
    let got = lifted("old").put_back("person-a", Acting::Person, true, &digest("old"), "new");
    assert_eq!(
        got,
        Ok(PutBack::Apply {
            body: "new".to_owned()
        })
    );
}

#[test]
fn a_block_that_changed_in_between_is_a_conflict_and_never_an_overwrite() {
    let got = lifted("old").put_back("person-a", Acting::Person, true, &digest("theirs"), "new");
    assert_eq!(
        got,
        Err(PutBackError::Conflict {
            expected: digest("old"),
            current: digest("theirs")
        })
    );
}

#[test]
fn a_change_that_went_back_is_no_conflict() {
    // A -> B -> A: the content is equal on purpose
    let got = lifted("A").put_back("person-a", Acting::Person, true, &digest("A"), "C");
    assert!(matches!(got, Ok(PutBack::Apply { .. })));
}

#[test]
fn another_actor_or_a_missing_right_gets_one_answer() {
    let lift = lifted("old");
    let stranger = lift.put_back("person-b", Acting::Person, true, &digest("old"), "x");
    let no_right = lift.put_back("person-a", Acting::Person, false, &digest("old"), "x");
    assert_eq!(stranger, Err(PutBackError::NotAllowed));
    assert_eq!(no_right, Err(PutBackError::NotAllowed));
    // and the answer does not depend on whether the block changed: no hint about the home's content
    let stranger_changed = lift.put_back("person-b", Acting::Person, true, &digest("other"), "x");
    assert_eq!(stranger_changed, Err(PutBackError::NotAllowed));
}

#[test]
fn an_ai_put_back_is_a_proposal_that_only_a_person_applies() {
    let lift = Lift::new(home(), "b1", digest("old"), "bot-1");
    let PutBack::Propose(note) = lift
        .put_back("bot-1", Acting::Ai, true, &digest("old"), "better")
        .unwrap()
    else {
        panic!("an AI put-back must not be applied");
    };
    assert_eq!(note.motivation(), Motivation::Editing);
    assert_eq!(note.body(), "better");
    assert_eq!(note.creator(), "bot-1");
    assert_eq!(note.target().block, "b1");
    // an AI seat cannot accept it
    assert_eq!(
        note.accept("bot-1", Acting::Ai, true, &digest("old")),
        Err(PutBackError::NotAllowed)
    );
    // a person accepts: the same put-back with the annotation's expect
    assert_eq!(
        note.accept("person-a", Acting::Person, true, &digest("old")),
        Ok(PutBack::Apply {
            body: "better".to_owned()
        })
    );
    // the block changed after the proposal: a conflict again
    assert!(matches!(
        note.accept("person-a", Acting::Person, true, &digest("changed")),
        Err(PutBackError::Conflict { .. })
    ));
    // a person without a write right on the home cannot accept
    assert_eq!(
        note.accept("person-a", Acting::Person, false, &digest("old")),
        Err(PutBackError::NotAllowed)
    );
}

#[test]
fn an_annotation_reads_back_from_its_serialized_form() {
    let PutBack::Propose(note) = Lift::new(home(), "b1", digest("old"), "bot-1")
        .put_back("bot-1", Acting::Ai, true, &digest("old"), "new")
        .unwrap()
    else {
        panic!("an AI put-back is a proposal");
    };
    let json = serde_json::to_string(&note).unwrap();
    assert!(json.contains("\"editing\""));
    assert_eq!(serde_json::from_str::<Annotation>(&json).unwrap(), note);
}

/// A flat structure of two parts and an opaque rest; the lens keeps the rest untouched.
struct Page;
#[derive(PartialEq, Debug, Clone)]
struct Flat {
    title: String,
    opaque: Vec<u8>,
}
struct Working {
    title: String,
    opaque: Vec<u8>,
}
impl Lens for Page {
    type Flat = Flat;
    type Lifted = Working;
    fn lift(flat: &Flat) -> Working {
        Working {
            title: flat.title.clone(),
            opaque: flat.opaque.clone(),
        }
    }
    fn lower(lifted: &Working) -> Flat {
        Flat {
            title: lifted.title.clone(),
            opaque: lifted.opaque.clone(),
        }
    }
}

/// A lens that drops what it does not model: it cannot round-trip and so it is read-only.
struct Lossy;
impl Lens for Lossy {
    type Flat = Flat;
    type Lifted = String;
    fn lift(flat: &Flat) -> String {
        flat.title.clone()
    }
    fn lower(title: &String) -> Flat {
        Flat {
            title: title.clone(),
            opaque: Vec::new(),
        }
    }
}

#[test]
fn a_lens_that_keeps_the_opaque_part_round_trips_and_one_that_drops_it_does_not() {
    let sample = Flat {
        title: "t".into(),
        opaque: vec![1, 2, 3],
    };
    assert!(round_trip_holds::<Page>(&sample));
    assert!(!round_trip_holds::<Lossy>(&sample));
}

#[test]
fn a_copy_has_the_provenance_of_what_was_lifted_and_no_way_back() {
    let lift = lifted("old");
    let at = chrono::DateTime::from_timestamp(1_800_000_000, 0).unwrap();
    let origin = lift.provenance("person-b", at);
    assert_eq!(origin.source_home, home());
    assert_eq!(origin.source_block, "b1");
    assert_eq!(origin.version, digest("old"));
    assert_eq!(origin.who, "person-b");
    // the copy is a new object: the provenance names no id for it, and it carries no `Lift`, so there is nothing to put back with
    let json = serde_json::to_string(&origin).unwrap();
    assert_eq!(
        serde_json::from_str::<fs_object::Provenance>(&json).unwrap(),
        origin
    );
}
