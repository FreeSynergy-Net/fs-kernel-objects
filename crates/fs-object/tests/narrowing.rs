//! The narrowing registry of a composite kind: a point has a floor, a narrowing below it is refused at install, it narrows only, and it
//! is switched on by data or by the person, never by install.

mod common;

use common::composite_kit::{Contact, NAME_SLOT, PHONE_SLOT};
use fs_object::{
    ActorId, AiCeiling, Authority, CheckToken, Chooser, CompositeKind, Declared, DoorProof, Floor,
    InPerson, Marking, Narrowing, NarrowingError, NarrowingPoint, NarrowingRegistry, ObjectId,
    Seat, Sight, SlotSpec, Slots, StoreProof, Widens,
};

struct Pointed;
impl Declared for Pointed {
    const NAME: &'static str = "pointed";
    const VERSION: u32 = 1;
    const MARKING: Marking = Marking::Sensitive;
    const SIGHT: Sight = Sight::Owner;
}
impl CompositeKind for Pointed {
    const SLOTS: &'static [SlotSpec] = &[SlotSpec {
        name: "name",
        kind: "name",
        multiple: false,
        required: true,
        rule: NAME_SLOT,
    }];
    const NARROWING_POINTS: &'static [NarrowingPoint] = &[NarrowingPoint {
        slot: "name",
        floor: Floor {
            marking: Marking::Sensitive,
            sight: Sight::Owner,
            ai_ceiling: AiCeiling::None,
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

fn no_digits(text: &str) -> bool {
    !text.chars().any(|c| c.is_ascii_digit())
}

fn at_floor(name: &'static str) -> Narrowing {
    Narrowing {
        name,
        slot: "name",
        marking: Marking::Sensitive,
        sight: Sight::Owner,
        ai_ceiling: AiCeiling::None,
        narrow: no_digits,
        reason: "a digit is not allowed",
    }
}

#[test]
fn a_kind_without_points_takes_no_narrowing() {
    let _ = PHONE_SLOT;
    let mut registry = NarrowingRegistry::<Contact>::new();
    assert_eq!(
        registry.install(at_floor("x")),
        Err(NarrowingError::NoPoint)
    );
}

#[test]
fn a_narrowing_below_its_floor_is_refused_at_install() {
    let mut registry = NarrowingRegistry::<Pointed>::new();
    let open = Narrowing {
        marking: Marking::Open,
        ..at_floor("a")
    };
    assert_eq!(
        registry.install(open),
        Err(NarrowingError::BelowFloor(Widens::Marking))
    );
    let wide = Narrowing {
        sight: Sight::Everyone,
        ..at_floor("b")
    };
    assert_eq!(
        registry.install(wide),
        Err(NarrowingError::BelowFloor(Widens::Sight))
    );
    let ai = Narrowing {
        ai_ceiling: AiCeiling::Read,
        ..at_floor("c")
    };
    assert_eq!(
        registry.install(ai),
        Err(NarrowingError::BelowFloor(Widens::AiCeiling))
    );
    assert_eq!(registry.install(at_floor("ok")), Ok(()));
    assert_eq!(
        registry.install(at_floor("ok")),
        Err(NarrowingError::Duplicate)
    );
}

fn actor() -> ActorId {
    "urn:uuid:01927f00-0000-7000-8000-0000000000a1"
        .parse()
        .unwrap()
}

fn person(may_write: bool) -> Seat {
    Seat::person(
        actor(),
        ObjectId::new(),
        may_write,
        DoorProof::mint(),
        InPerson::mint(),
    )
}

#[test]
fn install_never_switches_on_and_only_a_proven_authority_does() {
    let mut registry = NarrowingRegistry::<Pointed>::new();
    registry.install(at_floor("no-digits")).unwrap();
    assert_eq!(
        registry.decide("name", "Ada 7"),
        Ok(()),
        "installed is not on"
    );
    let by_person = Authority::person(&person(true)).unwrap();
    registry.activate("no-digits", &by_person).unwrap();
    assert_eq!(registry.chosen_by("no-digits"), Some(Chooser::Person));
    let refused = registry.decide("name", "Ada 7").unwrap_err();
    assert_eq!(refused.narrowing, "no-digits");
    assert_eq!(refused.reason, "a digit is not allowed");
    assert!(!format!("{refused}").contains("Ada"), "never the value");
    assert_eq!(registry.decide("name", "Ada"), Ok(()));
    assert_eq!(
        registry.decide("other", "Ada 7"),
        Ok(()),
        "only its own slot"
    );
    let by_data = Authority::data(StoreProof::mint());
    registry.deactivate("no-digits", &by_data).unwrap();
    assert_eq!(registry.decide("name", "Ada 7"), Ok(()));
    registry.activate("no-digits", &by_data).unwrap();
    assert_eq!(registry.chosen_by("no-digits"), Some(Chooser::Data));
    assert_eq!(
        registry.activate("ghost", &by_data),
        Err(NarrowingError::Unknown)
    );
}

#[test]
fn an_ai_seat_and_a_person_without_the_write_right_cannot_get_the_authority() {
    let ai = Seat::ai(actor(), ObjectId::new(), true, DoorProof::mint()).in_run("run-1");
    assert!(matches!(
        Authority::person(&ai),
        Err(NarrowingError::NotAPerson)
    ));
    assert!(matches!(
        Authority::person(&person(false)),
        Err(NarrowingError::NoWriteRight)
    ));
}
