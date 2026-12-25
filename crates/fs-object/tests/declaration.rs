//! The declaration at run time: fail-closed defaults, the golden row of a kind, role names, sight narrowing, slot rules.

mod common;

use common::Digits;
use fs_object::{
    AiCeiling, Declaration, Declared, Kind, Marking, RoleName, Share, Sight, SlotRule, Widens,
    declaration_of,
};

const FAMILY: RoleName = RoleName::new("family");
const FRIENDS: RoleName = RoleName::new("friends-2");

struct Phone;
impl Declared for Phone {
    const NAME: &'static str = "phone";
    const VERSION: u32 = 1;
    const MARKING: Marking = Marking::Sensitive;
    const SIGHT: Sight = Sight::Named(&[FAMILY]);
    const AI_CEILING: AiCeiling = AiCeiling::Read;
}
impl Kind for Phone {
    type Value = String;
    type Problem = String;
    fn check(_token: &fs_object::CheckToken, raw: &str) -> Result<String, String> {
        Ok(raw.to_owned())
    }
    fn text(value: &String) -> String {
        value.clone()
    }
}

struct Colour;
impl Declared for Colour {
    const NAME: &'static str = "colour";
    const VERSION: u32 = 1;
    const AI_CEILING: AiCeiling = AiCeiling::Read;
}
impl Kind for Colour {
    type Value = String;
    type Problem = String;
    fn check(_token: &fs_object::CheckToken, raw: &str) -> Result<String, String> {
        Ok(raw.to_owned())
    }
    fn text(value: &String) -> String {
        value.clone()
    }
}

#[test]
fn a_kind_without_a_declaration_fails_closed() {
    assert_eq!(
        declaration_of::<Digits>(),
        Declaration {
            marking: Marking::Open,
            sight: Sight::Owner,
            ai_ceiling: AiCeiling::None,
            accepts: &[],
        }
    );
}

/// The golden row of a kind: a weakening (a lower marking, a wider sight, a higher ceiling) turns this red and forces the
/// `VERSION` step of the kind in the same head.
#[test]
fn the_golden_declaration_row_of_a_kind() {
    assert_eq!(
        declaration_of::<Phone>(),
        Declaration {
            marking: Marking::Sensitive,
            sight: Sight::Named(&[FAMILY]),
            // declared Read, but the kind is sensitive: the effective ceiling is None
            ai_ceiling: AiCeiling::None,
            accepts: &[],
        }
    );
    assert_eq!(Phone::VERSION, 1);
    assert_eq!(declaration_of::<Colour>().ai_ceiling, AiCeiling::Read);
}

#[test]
#[should_panic(expected = "lower-case")]
fn a_bad_role_name_panics_at_run_time_and_does_not_compile_in_a_const() {
    let _ = RoleName::new("Family");
}

#[test]
fn role_names_are_checked() {
    assert_eq!(FAMILY.as_str(), "family");
    for bad in ["", "1abc", "has space", "under_score", &"a".repeat(65)] {
        let leaked: &'static str = Box::leak(bad.to_owned().into_boxed_str());
        assert!(
            std::panic::catch_unwind(|| RoleName::new(leaked)).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn a_sight_narrows_but_never_widens() {
    let family = Sight::Named(&[FAMILY]);
    let both = Sight::Named(&[FAMILY, FRIENDS]);
    assert!(Sight::Owner.is_within(&family));
    assert!(family.is_within(&both));
    assert!(family.is_within(&family));
    assert!(!both.is_within(&family));
    assert!(!family.is_within(&Sight::Owner));
    assert!(AiCeiling::None < AiCeiling::Read && AiCeiling::Read < AiCeiling::ReadWrite);
}

#[test]
fn a_slot_is_never_weaker_than_its_leaf_kind() {
    let same = SlotRule {
        marking: Marking::Sensitive,
        sight: Sight::Named(&[FAMILY]),
        ai_ceiling: AiCeiling::None,
        share: Share::Eligible,
    };
    assert_eq!(same.within::<Phone>(), Ok(()));
    let stricter = SlotRule {
        marking: Marking::Secret,
        sight: Sight::Owner,
        ai_ceiling: AiCeiling::None,
        share: Share::Never,
    };
    assert_eq!(stricter.within::<Phone>(), Ok(()));
    let weaker_marking = SlotRule {
        marking: Marking::Open,
        sight: Sight::Owner,
        ai_ceiling: AiCeiling::None,
        share: Share::Eligible,
    };
    assert_eq!(weaker_marking.within::<Phone>(), Err(Widens::Marking));
    let wider_sight = SlotRule {
        marking: Marking::Sensitive,
        sight: Sight::Named(&[FAMILY, FRIENDS]),
        ai_ceiling: AiCeiling::None,
        share: Share::Eligible,
    };
    assert_eq!(wider_sight.within::<Phone>(), Err(Widens::Sight));
}

/// A container kind: it names the kinds it may hold. The default of every other kind is an empty list (fail closed).
struct Shelf;
impl Declared for Shelf {
    const NAME: &'static str = "shelf";
    const VERSION: u32 = 1;
    const ACCEPTS: &'static [&'static str] = &["book", "shelf"];
}

#[test]
fn a_kind_accepts_nothing_unless_it_names_the_kinds() {
    assert_eq!(declaration_of::<Phone>().accepts, &[] as &[&str]);
    assert_eq!(declaration_of::<Colour>().accepts, &[] as &[&str]);
    assert_eq!(declaration_of::<Shelf>().accepts, &["book", "shelf"]);
}
