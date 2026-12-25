//! Composite kinds: every slot and the whole are at least as strict as their parts (marking, sight, AI ceiling).

mod common;

use common::composite_kit::{Contact, FAMILY, NAME_SLOT, Name, PHONE_SLOT, Phone};
use fs_object::{
    AiCeiling, CheckToken, CompositeKind, Declared, Kind, Marking, Share, Sight, SlotRule,
    SlotSpec, Slots, Widens, at_least_as_strict_as_its_slots, declaration_of,
};

#[test]
fn every_slot_is_at_least_as_strict_as_its_leaf_and_the_whole_as_its_slots() {
    assert_eq!(NAME_SLOT.within::<Name>(), Ok(()));
    assert_eq!(PHONE_SLOT.within::<Phone>(), Ok(()));
    let open_phone = SlotRule {
        marking: Marking::Open,
        sight: Sight::Owner,
        ai_ceiling: AiCeiling::None,
        share: Share::Never,
    };
    assert_eq!(open_phone.within::<Phone>(), Err(Widens::Marking));
    assert!(at_least_as_strict_as_its_slots::<Contact>());
    assert_eq!(declaration_of::<Contact>().ai_ceiling, AiCeiling::None);
}

/// An open composite with a required sensitive slot is more open than its part: the row says so.
struct Leaky;
impl Declared for Leaky {
    const NAME: &'static str = "leaky";
    const VERSION: u32 = 1;
}
impl CompositeKind for Leaky {
    const SLOTS: &'static [SlotSpec] = &[SlotSpec {
        name: "phone",
        kind: "phone",
        multiple: false,
        required: true,
        rule: PHONE_SLOT,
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

#[test]
fn a_whole_more_open_than_a_required_part_is_caught() {
    assert!(!at_least_as_strict_as_its_slots::<Leaky>());
}

/// An open composite with an OPTIONAL sensitive slot (a birth date): when the slot is filled the part would show unmasked.
struct LeakyOptional;
impl Declared for LeakyOptional {
    const NAME: &'static str = "leaky-optional";
    const VERSION: u32 = 1;
}
impl CompositeKind for LeakyOptional {
    const SLOTS: &'static [SlotSpec] = &[SlotSpec {
        name: "phone",
        kind: "phone",
        multiple: false,
        required: false,
        rule: PHONE_SLOT,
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

/// A sensitive composite with an optional slot that only the owner may see, but a wider sight of the whole.
struct WideWhole;
impl Declared for WideWhole {
    const NAME: &'static str = "wide-whole";
    const VERSION: u32 = 1;
    const MARKING: Marking = Marking::Sensitive;
    const SIGHT: Sight = Sight::Named(&[FAMILY]);
}
impl CompositeKind for WideWhole {
    const SLOTS: &'static [SlotSpec] = &[SlotSpec {
        name: "phone",
        kind: "phone",
        multiple: false,
        required: false,
        rule: PHONE_SLOT,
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

#[test]
fn an_optional_slot_counts_too() {
    assert!(!at_least_as_strict_as_its_slots::<LeakyOptional>());
    assert!(!at_least_as_strict_as_its_slots::<WideWhole>());
}

/// An open leaf that lets an AI seat read.
struct Geo;
impl Declared for Geo {
    const NAME: &'static str = "geo-point";
    const VERSION: u32 = 1;
    const AI_CEILING: AiCeiling = AiCeiling::Read;
}
impl Kind for Geo {
    type Value = String;
    type Problem = String;
    fn check(_t: &CheckToken, raw: &str) -> Result<String, String> {
        Ok(raw.to_owned())
    }
    fn text(v: &String) -> String {
        v.clone()
    }
}

/// A composite whose whole lets an AI read, over a slot that lets none.
struct AiWider;
impl Declared for AiWider {
    const NAME: &'static str = "ai-wider";
    const VERSION: u32 = 1;
    const AI_CEILING: AiCeiling = AiCeiling::Read;
}
impl CompositeKind for AiWider {
    const SLOTS: &'static [SlotSpec] = &[SlotSpec {
        name: "where",
        kind: "geo-point",
        multiple: false,
        required: false,
        rule: SlotRule {
            marking: Marking::Open,
            sight: Sight::Owner,
            ai_ceiling: AiCeiling::None,
            share: Share::Never,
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

#[test]
fn the_ai_ceiling_of_a_slot_and_of_the_whole_is_never_wider_than_the_leaf_and_the_slots() {
    let none = SlotRule {
        marking: Marking::Open,
        sight: Sight::Owner,
        ai_ceiling: AiCeiling::None,
        share: Share::Never,
    };
    let read = SlotRule {
        ai_ceiling: AiCeiling::Read,
        ..none
    };
    let write = SlotRule {
        ai_ceiling: AiCeiling::ReadWrite,
        ..none
    };
    assert_eq!(none.within::<Geo>(), Ok(()));
    assert_eq!(read.within::<Geo>(), Ok(()));
    assert_eq!(write.within::<Geo>(), Err(Widens::AiCeiling));
    assert!(!at_least_as_strict_as_its_slots::<AiWider>());
}
