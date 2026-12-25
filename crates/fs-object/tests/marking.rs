//! The marking at run time: a sensitive value is masked in Debug, plans and errors; a secret kind is refused loudly.

use fs_object::{CheckToken, Declared, Kind, MakeError, Marking, Object, WordError};

struct Pin;
impl Declared for Pin {
    const NAME: &'static str = "pin";
    const VERSION: u32 = 1;
    const MARKING: Marking = Marking::Sensitive;
}
impl Kind for Pin {
    type Value = String;
    type Problem = String;
    fn check(_token: &CheckToken, raw: &str) -> Result<String, String> {
        // a careless check: it echoes the raw input in its problem
        if raw.len() == 4 && raw.bytes().all(|b| b.is_ascii_digit()) {
            Ok(raw.to_owned())
        } else {
            Err(format!("bad pin {raw}"))
        }
    }
    fn text(value: &String) -> String {
        value.clone()
    }
}

struct Token;
impl Declared for Token {
    const NAME: &'static str = "token";
    const VERSION: u32 = 1;
    const MARKING: Marking = Marking::Secret;
}
impl Kind for Token {
    type Value = String;
    type Problem = String;
    fn check(_token: &CheckToken, raw: &str) -> Result<String, String> {
        Ok(raw.to_owned())
    }
    fn text(value: &String) -> String {
        value.clone()
    }
}

#[test]
fn a_sensitive_value_is_masked_in_debug_of_the_object_the_plan_and_the_planned() {
    let planned = Object::<Pin>::make("1234").unwrap();
    for shown in [
        format!("{:?}", planned.object),
        format!("{:?}", planned.plan),
        format!("{planned:?}"),
    ] {
        assert!(!shown.contains("1234"), "{shown}");
        assert!(shown.contains("<sensitive>"), "{shown}");
    }
    assert_eq!(planned.plan.marking(), Marking::Sensitive);
    // in-process access stays (the protection is the door's)
    assert_eq!(planned.object.text(), "1234");
}

#[test]
fn a_problem_of_a_sensitive_kind_never_echoes_the_raw_text() {
    let made = Object::<Pin>::make("99x9").unwrap_err();
    assert!(!format!("{made}").contains("99x9"));
    assert!(!format!("{made:?}").contains("99x9"));

    let object = Object::<Pin>::make("1234").unwrap().object;
    let changed = object.change("55y5").unwrap_err();
    assert!(matches!(&changed, WordError::Problem(refusal) if refusal.problem().is_none()));
    assert!(matches!(&made, MakeError::Problem(refusal) if refusal.problem().is_none()));
    assert!(!format!("{changed}").contains("55y5"));
    assert!(!format!("{changed:?}").contains("55y5"));
}

#[test]
fn a_secret_kind_is_refused_loudly_and_the_raw_text_is_nowhere() {
    let made = Object::<Token>::make("s3cret-value").unwrap_err();
    assert!(matches!(made, MakeError::SecretNeedsVault));
    assert!(format!("{made}").contains("secret-needs-vault"));
    assert!(!format!("{made}").contains("s3cret-value"));
    assert!(!format!("{made:?}").contains("s3cret-value"));

    let id = fs_object::ObjectId::new();
    let revision = fs_object::Revision::first();
    let restored = Object::<Token>::restore_from(id, revision, false, "s3cret-value").unwrap_err();
    assert!(matches!(restored, MakeError::SecretNeedsVault));
}

#[test]
fn the_markings_order_and_the_strictest_wins() {
    assert!(Marking::Open < Marking::Sensitive && Marking::Sensitive < Marking::Secret);
    assert_eq!(Marking::Open.strictest(Marking::Secret), Marking::Secret);
    assert_eq!(
        Marking::Sensitive.strictest(Marking::Open),
        Marking::Sensitive
    );
    assert!(!Marking::Open.is_masked() && Marking::Sensitive.is_masked());
}
