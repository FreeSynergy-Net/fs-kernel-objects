//! The contract at run time: make runs the check, the record words follow the state, serde goes through the check.
//! The compile-time twins of the sealed rows are in `tests/sealed.rs` (trybuild).

mod common;

use common::{Digits, NotDigits};
use fs_object::{MakeError, Object, ObjectId, Refused, Revision, Word, WordError};

#[test]
fn make_runs_the_check_and_a_failing_text_makes_no_object() {
    let planned = Object::<Digits>::make("1234").unwrap();
    assert_eq!(planned.object.text(), "1234");
    assert_eq!(planned.object.revision(), Revision::first());
    assert_eq!(planned.plan.word(), Word::Create);
    assert_eq!(planned.plan.text(), Some("1234"));
    assert!(matches!(
        Object::<Digits>::make("12a4"),
        Err(MakeError::Problem(refusal)) if refusal.problem() == Some(&NotDigits("12a4".into()))
    ));
    assert!(Object::<Digits>::make("").is_err());
    assert!(Object::<Digits>::make("123456789").is_err());
}

#[test]
fn change_checks_the_new_text_and_raises_the_revision() {
    let object = Object::<Digits>::make("1").unwrap().object;
    let changed = object.change("22").unwrap();
    assert_eq!(changed.object.id(), object.id());
    assert_eq!(changed.object.revision().number(), 2);
    assert_eq!(changed.plan.word(), Word::Change);
    assert_eq!(changed.plan.target(), object.id());
    assert!(matches!(object.change("x"), Err(WordError::Problem(_))));
}

#[test]
fn the_words_follow_the_state() {
    let live = Object::<Digits>::make("7").unwrap().object;
    assert_eq!(live.restore().unwrap_err(), Refused::NotDeleted);
    assert_eq!(live.purge().unwrap_err(), Refused::NotDeleted);

    let deleted = live.delete().unwrap();
    assert_eq!(deleted.plan.word(), Word::Delete);
    assert_eq!(deleted.plan.text(), None);
    assert!(deleted.object.is_deleted());
    assert_eq!(deleted.object.delete().unwrap_err(), Refused::Deleted);
    assert!(matches!(
        deleted.object.change("8"),
        Err(WordError::State(Refused::Deleted))
    ));

    let back = deleted.object.restore().unwrap();
    assert!(!back.object.is_deleted());
    assert_eq!(back.plan.text(), Some("7"));
    assert_eq!(back.object.revision().number(), 3);

    let purged = deleted.object.purge().unwrap();
    assert_eq!(purged.plan.word(), Word::Purge);
    assert_eq!(purged.plan.text(), None);
}

#[test]
fn serde_goes_through_the_check() {
    let object = Object::<Digits>::make("42").unwrap().object;
    let json = serde_json::to_string(&object).unwrap();
    let back: Object<Digits> = serde_json::from_str(&json).unwrap();
    assert_eq!(back, object);

    let bad = serde_json::json!({
        "id": ObjectId::new(), "revision": 1, "kind": "digits", "version": 1, "text": "4x"
    });
    assert!(serde_json::from_value::<Object<Digits>>(bad).is_err());

    let other_kind = serde_json::json!({
        "id": ObjectId::new(), "revision": 1, "kind": "other", "version": 1, "text": "42"
    });
    assert!(serde_json::from_value::<Object<Digits>>(other_kind).is_err());

    let revision_zero = serde_json::json!({
        "id": ObjectId::new(), "revision": 0, "kind": "digits", "version": 1, "text": "42"
    });
    assert!(serde_json::from_value::<Object<Digits>>(revision_zero).is_err());
}

#[test]
fn restore_from_checks_the_stored_text_again() {
    let id = ObjectId::new();
    let revision = Revision::from_number(5).unwrap();
    assert!(Object::<Digits>::restore_from(id, revision, false, "9").is_ok());
    assert!(Object::<Digits>::restore_from(id, revision, false, "nine").is_err());
}
