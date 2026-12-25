//! Lift and put back: the decision of a put-back, the AI proposal and its person's accept, the three ways a creator is set, and the
//! round trip of a lens. The tests act as the door through the dev feature `door-mint`.

use fs_object::{
    ActorId, Annotation, AnnotationParts, BlockDigest, BlockParts, DoorProof, InPerson, Lens, Lift,
    Motivation, ObjectId, PutBack, PutBackError, Seat, StoreProof, StoredAnnotation, block_digest,
    round_trip_holds,
};

fn home() -> ObjectId {
    "01927f00-0000-7000-8000-000000000001".parse().unwrap()
}

fn actor(n: u8) -> ActorId {
    format!("urn:uuid:01927f00-0000-7000-8000-0000000000a{n}")
        .parse()
        .unwrap()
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

fn person(n: u8, may_write: bool) -> Seat {
    Seat::person(
        actor(n),
        home(),
        may_write,
        DoorProof::mint(),
        InPerson::mint(),
    )
}

fn bot(n: u8) -> Seat {
    Seat::ai(actor(n), home(), true, DoorProof::mint()).in_run("run-1")
}

#[test]
fn a_person_puts_a_block_back_when_nothing_changed() {
    let lift = Lift::new(&person(1, true), "b1", digest("old"));
    let got = lift.put_back(&person(1, true), &digest("old"), "new");
    assert_eq!(
        got,
        Ok(PutBack::Apply {
            body: "new".to_owned()
        })
    );
}

#[test]
fn a_block_that_changed_in_between_is_a_conflict_and_a_change_that_went_back_is_not() {
    let lift = Lift::new(&person(1, true), "b1", digest("old"));
    assert_eq!(
        lift.put_back(&person(1, true), &digest("theirs"), "new"),
        Err(PutBackError::Conflict {
            expected: digest("old"),
            current: digest("theirs")
        })
    );
    // A -> B -> A: the content is equal on purpose
    assert!(lift.put_back(&person(1, true), &digest("old"), "C").is_ok());
}

#[test]
fn another_actor_another_home_or_a_missing_right_get_one_answer_with_no_hint() {
    let lift = Lift::new(&person(1, true), "b1", digest("old"));
    let other_home: ObjectId = "01927f00-0000-7000-8000-000000000002".parse().unwrap();
    let elsewhere = Seat::person(
        actor(1),
        other_home,
        true,
        DoorProof::mint(),
        InPerson::mint(),
    );
    for seat in [person(2, true), person(1, false), elsewhere] {
        // the answer does not depend on whether the block changed: no hint about the home's content
        assert_eq!(
            lift.put_back(&seat, &digest("old"), "x"),
            Err(PutBackError::NotAllowed)
        );
        assert_eq!(
            lift.put_back(&seat, &digest("other"), "x"),
            Err(PutBackError::NotAllowed)
        );
    }
}

#[test]
fn an_ai_put_back_is_a_proposal_only_a_person_accepts_once() {
    let lift = Lift::new(&bot(7), "b1", digest("old"));
    let PutBack::Propose(note) = lift.put_back(&bot(7), &digest("old"), "better").unwrap() else {
        panic!("an AI put-back must not be applied");
    };
    assert_eq!(note.motivation(), Motivation::Editing);
    assert_eq!(
        (note.body(), note.creator(), note.run()),
        ("better", actor(7), Some("run-1"))
    );
    assert_eq!(note.target().block(), "b1");
    // the body is the content of a block: never in Debug
    assert!(!format!("{note:?}").contains("better"));
    // an AI seat cannot accept it, a person without a write right cannot, a person for another home cannot
    assert!(Annotation::propose(&bot(7), "b1".into(), digest("old"), "x".into()).is_ok());
    let again = Annotation::propose(&bot(7), "b1".into(), digest("old"), "better".into()).unwrap();
    assert_eq!(
        again.accept(&bot(7), &digest("old")),
        Err(PutBackError::NotAllowed)
    );
    let again = Annotation::propose(&bot(7), "b1".into(), digest("old"), "better".into()).unwrap();
    assert_eq!(
        again.accept(&person(1, false), &digest("old")),
        Err(PutBackError::NotAllowed)
    );
    // a person accepts; a change after the proposal is a conflict again
    let ok = Annotation::propose(&bot(7), "b1".into(), digest("old"), "better".into()).unwrap();
    assert_eq!(
        ok.accept(&person(1, true), &digest("old")),
        Ok(PutBack::Apply {
            body: "better".to_owned()
        })
    );
    assert!(matches!(
        note.accept(&person(1, true), &digest("changed")),
        Err(PutBackError::Conflict { .. })
    ));
}

#[test]
fn the_creator_is_the_seat_or_the_store_never_the_payload() {
    let parts = || AnnotationParts {
        home: home(),
        block: "b1".to_owned(),
        expect: digest("old"),
        body: "text".to_owned(),
        motivation: Motivation::Editing,
        claimed_creator: Some("a trusted colleague".to_owned()),
    };
    // an import re-stamps with the importing seat; the claim is kept only as untrusted text
    let imported = Annotation::import(parts(), &bot(9)).unwrap();
    assert_eq!(imported.creator(), actor(9));
    assert_eq!(imported.untrusted_creator(), Some("a trusted colleague"));
    // an import is refused for a seat of another home or without a write right, with one answer
    let other_home: ObjectId = "01927f00-0000-7000-8000-000000000002".parse().unwrap();
    let elsewhere = Seat::ai(actor(9), other_home, true, DoorProof::mint());
    let read_only = Seat::ai(actor(9), home(), false, DoorProof::mint());
    assert_eq!(
        Annotation::import(parts(), &elsewhere),
        Err(PutBackError::NotAllowed)
    );
    assert_eq!(
        Annotation::import(parts(), &read_only),
        Err(PutBackError::NotAllowed)
    );
    // a person's seat carries no run
    assert_eq!(person(1, true).in_run("run-1").run(), None);
    // a read back from our own store keeps the creator the door stored
    let row = StoredAnnotation {
        parts: parts(),
        creator: actor(4),
        run: None,
    };
    let read = Annotation::from_store(row, StoreProof::mint());
    assert_eq!(read.creator(), actor(4));
    // a serialized annotation carries its creator out; there is no way to read one back from a payload
    assert!(
        serde_json::to_string(&read)
            .unwrap()
            .contains(&actor(4).to_string())
    );
}

#[test]
fn a_copy_has_the_provenance_of_what_was_lifted() {
    let lift = Lift::new(&person(1, true), "b1", digest("old"));
    let at = chrono::DateTime::from_timestamp(1_800_000_000, 0).unwrap();
    let origin = lift.provenance(actor(2), at);
    assert_eq!(
        (origin.source_home, origin.source_block.as_str()),
        (home(), "b1")
    );
    assert_eq!((origin.version, origin.who), (digest("old"), actor(2)));
    let json = serde_json::to_string(&origin).unwrap();
    assert_eq!(
        serde_json::from_str::<fs_object::Provenance>(&json).unwrap(),
        origin
    );
}

#[test]
fn an_actor_id_has_one_spelling() {
    let one: ActorId = "01927F00-0000-7000-8000-0000000000A1".parse().unwrap();
    assert_eq!(one, actor(1));
    assert_eq!(
        one.to_string(),
        "urn:uuid:01927f00-0000-7000-8000-0000000000a1"
    );
    assert!("not an id".parse::<ActorId>().is_err());
    // the nil id names nobody
    assert!(
        "urn:uuid:00000000-0000-0000-0000-000000000000"
            .parse::<ActorId>()
            .is_err()
    );
}

/// A flat structure of two parts and an opaque rest; the lens keeps the rest untouched.
struct Page;
#[derive(PartialEq, Debug, Clone)]
struct Flat {
    title: String,
    opaque: Vec<u8>,
}
impl Lens for Page {
    type Flat = Flat;
    type Lifted = Flat;
    fn lift(flat: &Flat) -> Flat {
        flat.clone()
    }
    fn lower(lifted: &Flat) -> Flat {
        lifted.clone()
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
