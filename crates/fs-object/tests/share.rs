//! The person's share choices: data per part, fail closed, a `Never` slot refuses, `left_out` names slots only.

mod common;

use common::composite_kit::{Contact, Name, Phone, leaf};
use fs_object::{ShareChoices, ShareError, ShareRow, Slots};

fn ada() -> Slots<Contact> {
    let mut slots = Slots::new();
    slots.put("name", &leaf::<Name>("Ada")).unwrap();
    slots.put("phones", &leaf::<Phone>("+4930")).unwrap();
    slots
}

#[test]
fn nothing_is_shared_until_the_person_chooses_and_the_left_out_slots_are_named() {
    let view = ShareChoices::<Contact>::new().view(&ada());
    assert_eq!(view.rows, []);
    assert_eq!(view.left_out, ["name", "phones"]);
}

#[test]
fn a_chosen_part_is_shared_and_a_second_choice_replaces_the_first() {
    let mut choices = ShareChoices::<Contact>::new();
    choices.choose("name", 0, true).unwrap();
    let view = choices.view(&ada());
    assert_eq!(view.rows.len(), 1);
    assert_eq!(view.rows[0].slot, "name");
    assert_eq!(view.left_out, ["phones"]);
    choices.choose("name", 0, false).unwrap();
    assert_eq!(choices.rows().len(), 1);
    assert_eq!(choices.view(&ada()).rows, []);
}

#[test]
fn a_never_slot_and_an_unknown_slot_refuse_the_choice() {
    let mut choices = ShareChoices::<Contact>::new();
    assert_eq!(
        choices.choose("phones", 0, true),
        Err(ShareError::Never("phones"))
    );
    assert!(matches!(
        choices.choose("colour", 0, true),
        Err(ShareError::Unknown(_))
    ));
    assert_eq!(choices.rows(), []);
}

#[test]
fn stored_rows_are_checked_again_and_the_debug_text_shows_no_value() {
    let bad = [ShareRow {
        slot: "phones".to_owned(),
        seq: 0,
        shared: true,
    }];
    assert_eq!(
        ShareChoices::<Contact>::from_rows(&bad).unwrap_err(),
        ShareError::Never("phones")
    );
    let ok = [ShareRow {
        slot: "name".to_owned(),
        seq: 0,
        shared: true,
    }];
    let choices = ShareChoices::<Contact>::from_rows(&ok).unwrap();
    assert_eq!(choices.rows(), ok);
    assert!(!format!("{:?}", choices.view(&ada())).contains("Ada"));
}

mod listed {
    use fs_object::{
        AiCeiling, CheckToken, CompositeKind, Declared, Marking, ShareChoices, Sight, SlotRule,
        SlotSpec, Slots,
    };

    use super::{Name, leaf};

    struct Card;
    impl Declared for Card {
        const NAME: &'static str = "card";
        const VERSION: u32 = 1;
    }
    impl CompositeKind for Card {
        const SLOTS: &'static [SlotSpec] = &[SlotSpec {
            name: "nicks",
            kind: "name",
            multiple: true,
            required: false,
            rule: SlotRule {
                marking: Marking::Open,
                sight: Sight::Everyone,
                ai_ceiling: AiCeiling::None,
                share: fs_object::Share::Eligible,
            },
        }];
        type Value = String;
        type Problem = String;
        fn check_slots(_t: &CheckToken, _s: &Slots<Self>) -> Result<String, String> {
            Ok(String::new())
        }
        fn text(v: &String) -> String {
            v.clone()
        }
    }

    fn nicks(list: &[&str]) -> Slots<Card> {
        let mut slots = Slots::new();
        for nick in list {
            slots.put("nicks", &leaf::<Name>(nick)).unwrap();
        }
        slots
    }

    #[test]
    fn an_edited_shared_part_is_not_shared_after_the_change() {
        let before = nicks(&["Ada", "Bea"]);
        let mut choices = ShareChoices::<Card>::new();
        choices.choose("nicks", 0, true).unwrap();
        choices.choose("nicks", 1, true).unwrap();
        let after = nicks(&["Ada", "Cy"]);
        let kept = choices.kept_after(&before, &after);
        assert_eq!(kept.view(&after).rows.len(), 1, "only the unchanged part");
        assert_eq!(kept.view(&after).rows[0].slot, "nicks");
        assert_eq!(kept.rows().len(), 1);
    }

    #[test]
    fn after_removing_item_zero_item_one_is_not_shared() {
        let before = nicks(&["Ada", "Bea"]);
        let mut choices = ShareChoices::<Card>::new();
        choices.choose("nicks", 1, true).unwrap();
        let after = nicks(&["Bea"]);
        let kept = choices.kept_after(&before, &after);
        assert_eq!(kept.rows(), []);
        let view = kept.view(&after);
        assert_eq!(view.rows, []);
        assert_eq!(view.left_out, ["nicks"]);
    }
}
