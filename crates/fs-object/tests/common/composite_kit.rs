//! The fixtures of the composite tests: two leaf kinds (name, phone), their slot rules and one composite.
#![allow(dead_code)]

use fs_object::{
    AiCeiling, CheckToken, CompositeKind, Declared, Kind, Marking, Object, RoleName, Share, Sight,
    SlotRule, SlotSpec, Slots,
};

pub const FAMILY: RoleName = RoleName::new("family");

pub struct Name;
impl Declared for Name {
    const NAME: &'static str = "name";
    const VERSION: u32 = 1;
    const SIGHT: Sight = Sight::Everyone;
}
impl Kind for Name {
    type Value = String;
    type Problem = String;
    fn check(_t: &CheckToken, raw: &str) -> Result<String, String> {
        (!raw.trim().is_empty())
            .then(|| raw.trim().to_owned())
            .ok_or_else(|| "empty".to_owned())
    }
    fn text(v: &String) -> String {
        v.clone()
    }
}

pub struct Phone;
impl Declared for Phone {
    const NAME: &'static str = "phone";
    const VERSION: u32 = 1;
    const MARKING: Marking = Marking::Sensitive;
    const SIGHT: Sight = Sight::Named(&[FAMILY]);
}
impl Kind for Phone {
    type Value = String;
    type Problem = String;
    fn check(_t: &CheckToken, raw: &str) -> Result<String, String> {
        raw.chars()
            .all(|c| c.is_ascii_digit() || c == '+')
            .then(|| raw.to_owned())
            .ok_or_else(|| "digits".to_owned())
    }
    fn text(v: &String) -> String {
        v.clone()
    }
}

pub const NAME_SLOT: SlotRule = SlotRule {
    marking: Marking::Open,
    sight: Sight::Everyone,
    ai_ceiling: AiCeiling::None,
    share: Share::Eligible,
};
pub const PHONE_SLOT: SlotRule = SlotRule {
    marking: Marking::Sensitive,
    sight: Sight::Owner,
    ai_ceiling: AiCeiling::None,
    share: Share::Never,
};

/// A composite: one name (required), phones (a list). Sensitive as a whole, because it holds a phone.
pub struct Contact;
impl Declared for Contact {
    const NAME: &'static str = "contact";
    const VERSION: u32 = 1;
    const MARKING: Marking = Marking::Sensitive;
    const SIGHT: Sight = Sight::Owner;
}
impl CompositeKind for Contact {
    const SLOTS: &'static [SlotSpec] = &[
        SlotSpec {
            name: "name",
            kind: "name",
            multiple: false,
            required: true,
            rule: NAME_SLOT,
        },
        SlotSpec {
            name: "phones",
            kind: "phone",
            multiple: true,
            required: false,
            rule: PHONE_SLOT,
        },
    ];
    type Value = String;
    type Problem = String;
    fn check_slots(_t: &CheckToken, slots: &Slots<Self>) -> Result<String, String> {
        if slots.texts("name")[0] == "nobody" {
            return Err("a contact is somebody".to_owned());
        }
        Ok(format!(
            "{}|{}",
            slots.texts("name")[0],
            slots.texts("phones").join(",")
        ))
    }
    fn text(v: &String) -> String {
        v.clone()
    }
}

pub fn leaf<K: Kind>(raw: &str) -> Object<K> {
    Object::<K>::make(raw).expect("a leaf").object
}
