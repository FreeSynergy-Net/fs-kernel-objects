//! The record words of a composite and the rows it is stored as: the plan carries the rows, a stored row is checked again, a deleted
//! composite cannot change, and a sensitive composite shows no value.

mod common;

use common::composite_kit::{Contact, Name, Phone, leaf};
use fs_object::{
    Composite, CompositeWordError, ObjectId, Refused, RowError, SlotError, SlotRow, SlotValue,
    Slots, Word,
};

fn ada() -> Slots<Contact> {
    let mut slots = Slots::new();
    slots.put("name", &leaf::<Name>("Ada")).unwrap();
    slots.put("phones", &leaf::<Phone>("+4930")).unwrap();
    slots.put("phones", &leaf::<Phone>("+4931")).unwrap();
    slots
}

#[test]
fn create_carries_the_slot_rows_in_slot_order_with_the_kind_and_its_version() {
    let made = Composite::<Contact>::make_from_slots(&ada()).unwrap();
    assert_eq!(made.plan.word(), Word::Create);
    assert_eq!(made.plan.text(), Some("Ada|+4930,+4931"));
    let rows = made.plan.rows();
    assert_eq!(rows.len(), 3);
    assert_eq!(
        (rows[0].slot.as_str(), rows[0].kind.as_str()),
        ("name", "name")
    );
    assert_eq!(
        (rows[1].slot.as_str(), rows[2].slot.as_str()),
        ("phones", "phones")
    );
    assert_eq!(rows[1].kind_version, 1);
    assert_eq!(rows[1].value, SlotValue::Text("+4930".to_owned()));
    // a sensitive composite never shows a value, not in the object and not in the plan or its rows
    let shown = format!("{made:?}");
    assert!(!shown.contains("Ada") && !shown.contains("4930"), "{shown}");
}

#[test]
fn change_delete_restore_purge_are_the_same_set_as_an_object() {
    let first = Composite::<Contact>::make_from_slots(&ada())
        .unwrap()
        .composite;
    let mut other = Slots::<Contact>::new();
    other.put("name", &leaf::<Name>("Bea")).unwrap();
    let changed = first.change(&other).unwrap();
    assert_eq!(changed.plan.word(), Word::Change);
    assert_eq!(changed.composite.id(), first.id());
    assert_eq!(changed.plan.rows().len(), 1);
    assert!(changed.composite.revision() > first.revision());
    let gone = changed.composite.delete().unwrap();
    assert_eq!(gone.plan.word(), Word::Delete);
    assert!(gone.plan.rows().is_empty() && gone.plan.text().is_none());
    assert!(gone.composite.is_deleted());
    // a deleted composite cannot change, delete again or purge before restore; restore brings back the rows
    assert!(matches!(
        gone.composite.change(&other),
        Err(CompositeWordError::State(Refused::Deleted))
    ));
    assert_eq!(gone.composite.delete().unwrap_err(), Refused::Deleted);
    let back = gone.composite.restore().unwrap();
    assert_eq!(back.plan.rows().len(), 1);
    assert_eq!(back.composite.restore().unwrap_err(), Refused::NotDeleted);
    let trash = back.composite.delete().unwrap().composite;
    assert_eq!(trash.purge().unwrap().plan.word(), Word::Purge);
}

#[test]
fn rows_read_back_into_the_same_composite_and_every_row_is_checked_again() {
    let made = Composite::<Contact>::make_from_slots(&ada()).unwrap();
    let rows: Vec<SlotRow> = made.plan.rows().to_vec();
    let slots = Slots::<Contact>::from_rows(&rows, |_| true).unwrap();
    let read = Composite::<Contact>::restore_from(
        made.composite.id(),
        made.composite.revision(),
        false,
        &slots,
    )
    .unwrap();
    assert_eq!(read.text(), made.composite.text());
    // the kind crate re-runs the leaf's own check: a row it refuses refuses the whole read, by position
    let strict =
        |row: &SlotRow| row.slot != "phones" || row.value != SlotValue::Text("+4931".to_owned());
    assert_eq!(
        Slots::<Contact>::from_rows(&rows, strict).err(),
        Some(RowError::Rejected(2))
    );
}

#[test]
fn a_stored_row_that_breaks_the_shape_of_the_kind_is_refused() {
    let row = |slot: &str, kind: &str, text: &str| SlotRow {
        slot: slot.to_owned(),
        kind: kind.to_owned(),
        kind_version: 1,
        value: SlotValue::Text(text.to_owned()),
    };
    let unknown = [row("nope", "name", "x")];
    assert_eq!(
        Slots::<Contact>::from_rows(&unknown, |_| true).err(),
        Some(RowError::Slot(SlotError::UnknownStored("nope".to_owned())))
    );
    let wrong = [row("name", "phone", "x")];
    assert!(matches!(
        Slots::<Contact>::from_rows(&wrong, |_| true),
        Err(RowError::Slot(SlotError::WrongStoredKind { .. }))
    ));
    let twice = [row("name", "name", "a"), row("name", "name", "b")];
    assert_eq!(
        Slots::<Contact>::from_rows(&twice, |_| true).err(),
        Some(RowError::Slot(SlotError::NotMultiple("name")))
    );
    // a reference where the slot holds a leaf is no row of this kind
    let reference = [SlotRow {
        slot: "name".to_owned(),
        kind: "name".to_owned(),
        kind_version: 1,
        value: SlotValue::Ref {
            id: ObjectId::new(),
            kind: "name".to_owned(),
        },
    }];
    assert!(matches!(
        Slots::<Contact>::from_rows(&reference, |_| true),
        Err(RowError::Slot(SlotError::WrongStoredKind { .. }))
    ));
    // a stored composite without its required slot is refused again at read
    let empty = Slots::<Contact>::from_rows(&[], |_| true).unwrap();
    assert!(
        Composite::<Contact>::restore_from(
            ObjectId::new(),
            fs_object::Revision::first(),
            false,
            &empty
        )
        .is_err()
    );
}
