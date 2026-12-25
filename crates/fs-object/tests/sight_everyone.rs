//! `Sight::Everyone`: the widest sight; the order Owner < Named < Everyone, and a slot over an Everyone leaf.

mod common;

use fs_object::{
    AiCeiling, Declared, Kind, Marking, RoleName, Share, Sight, SlotRule, Widens, declaration_of,
};

const FAMILY: RoleName = RoleName::new("family");

struct Currency;
impl Declared for Currency {
    const NAME: &'static str = "currency-code";
    const VERSION: u32 = 1;
    const SIGHT: Sight = Sight::Everyone;
}
impl Kind for Currency {
    type Value = String;
    type Problem = String;
    fn check(_token: &fs_object::CheckToken, raw: &str) -> Result<String, String> {
        Ok(raw.to_owned())
    }
    fn text(value: &String) -> String {
        value.clone()
    }
}

/// A leaf that keeps the default (owner-only) sight.
struct Narrow;
impl Declared for Narrow {
    const NAME: &'static str = "narrow";
    const VERSION: u32 = 1;
}
impl Kind for Narrow {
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
fn everyone_is_the_widest_and_only_within_itself() {
    let named = Sight::Named(&[FAMILY]);
    assert!(Sight::Owner.is_within(&Sight::Everyone));
    assert!(named.is_within(&Sight::Everyone));
    assert!(Sight::Everyone.is_within(&Sight::Everyone));
    assert!(!Sight::Everyone.is_within(&Sight::Owner));
    assert!(!Sight::Everyone.is_within(&named));
    assert!(!Sight::Everyone.is_within(&Sight::Named(&[])));
}

#[test]
fn the_declaration_of_an_everyone_kind_is_golden() {
    let d = declaration_of::<Currency>();
    assert_eq!(d.sight, Sight::Everyone);
    assert_eq!(d.marking, Marking::Open);
    assert_eq!(d.ai_ceiling, AiCeiling::None);
}

#[test]
fn a_slot_over_an_everyone_leaf_may_narrow_but_never_widen() {
    for narrower in [Sight::Everyone, Sight::Named(&[FAMILY]), Sight::Owner] {
        let rule = SlotRule {
            marking: Marking::Open,
            sight: narrower,
            ai_ceiling: AiCeiling::None,
            share: Share::Eligible,
        };
        assert_eq!(rule.within::<Currency>(), Ok(()));
    }
    // A leaf narrower than Everyone can never be widened by a slot.
    let widened = SlotRule {
        marking: Marking::Open,
        sight: Sight::Everyone,
        ai_ceiling: AiCeiling::None,
        share: Share::Eligible,
    };
    assert_eq!(widened.within::<Narrow>(), Err(Widens::Sight));
    let named = SlotRule {
        marking: Marking::Open,
        sight: Sight::Named(&[FAMILY]),
        ai_ceiling: AiCeiling::None,
        share: Share::Eligible,
    };
    assert_eq!(named.within::<Narrow>(), Err(Widens::Sight));
}
