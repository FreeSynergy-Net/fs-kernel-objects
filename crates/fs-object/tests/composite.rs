//! Composite kinds: slots take leaf objects, required slots, the sealed cross-slot check, masking.

mod common;

use common::composite_kit::{Contact, Name, Phone, leaf};
use fs_object::{Composite, CompositeError, SlotError, Slots};

#[test]
fn a_composite_is_made_from_checked_leaf_objects() {
    let mut slots = Slots::<Contact>::new();
    slots
        .put("name", &leaf::<Name>("Ada"))
        .unwrap()
        .put("phones", &leaf::<Phone>("+4930"))
        .unwrap();
    slots.put("phones", &leaf::<Phone>("+4931")).unwrap();
    let made = Composite::<Contact>::make_from_slots(&slots)
        .expect("a composite")
        .composite;
    assert_eq!(made.text(), "Ada|+4930,+4931");
}

#[test]
fn a_required_slot_must_have_a_value_and_the_slot_rules_hold() {
    let mut slots = Slots::<Contact>::new();
    assert!(matches!(
        Composite::<Contact>::make_from_slots(&slots).map(|p| p.composite),
        Err(CompositeError::Missing("name"))
    ));
    assert_eq!(
        slots.put("nope", &leaf::<Name>("x")).err(),
        Some(SlotError::Unknown("nope"))
    );
    assert!(matches!(
        slots.put("name", &leaf::<Phone>("+1")),
        Err(SlotError::WrongKind { .. })
    ));
    slots.put("name", &leaf::<Name>("Ada")).unwrap();
    assert_eq!(
        slots.put("name", &leaf::<Name>("Bob")).err(),
        Some(SlotError::NotMultiple("name"))
    );
}

#[test]
fn the_cross_slot_check_runs_and_a_sensitive_composite_gives_nothing_back() {
    let mut slots = Slots::<Contact>::new();
    slots.put("name", &leaf::<Name>("nobody")).unwrap();
    let err = Composite::<Contact>::make_from_slots(&slots).expect_err("refused");
    assert_eq!(format!("{err:?}"), "Problem(masked)");
    let CompositeError::Problem(held) = err else {
        panic!("a problem")
    };
    assert!(held.problem().is_none());
    let mut ok = Slots::<Contact>::new();
    ok.put("name", &leaf::<Name>("Ada")).unwrap();
    let made = Composite::<Contact>::make_from_slots(&ok)
        .unwrap()
        .composite;
    assert!(!format!("{made:?}").contains("Ada"));
}
