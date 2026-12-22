//! The two required tests of ADR 0098: leaving a field out is red, and appending is a new step.
//!
//! Pattern: Test Oracle - the mutant (a dropped field) must turn the check red, the intact group must pass.

use fs_kernel_types::kit::{ALL, Kit, KitField, MEASURE, PERSON_REF, WALL_TIME};
use fs_kernel_types::{BasicType as B, PERSON_ART_WORDS};

use super::check::{GroupProblem, check_group};
use super::group::{Presence, join};
use crate::v5::spec::{Col, Logical, Table};
use crate::v5::tables::ART;
use crate::{kit_add, kit_checks, kit_cols};

kit_cols!(PR_REQ = PERSON_REF, "p", Presence::Required, 1);
kit_cols!(PR_OPT = PERSON_REF, "p", Presence::Optional, 1);
kit_cols!(WT_REQ = WALL_TIME, "p", Presence::Required, 1);
kit_cols!(WT_OPT = WALL_TIME, "p", Presence::Optional, 1);
kit_cols!(ME_REQ = MEASURE, "p", Presence::Required, 1);
kit_cols!(ME_OPT = MEASURE, "p", Presence::Optional, 1);
kit_checks!(PR_CHECKS = PERSON_REF, "p", 1);
kit_checks!(WT_CHECKS = WALL_TIME, "p", 1);
kit_checks!(ME_CHECKS = MEASURE, "p", 1);
kit_add!(PR_ADD = PERSON_REF, "t", "p", 1);
kit_add!(WT_ADD = WALL_TIME, "t", "p", 1);
kit_add!(ME_ADD = MEASURE, "t", "p", 1);

/// The kits this file tests; a new kit in `fs_kernel_types::kit::ALL` without a line here is red.
const TESTED: &[&Kit] = &[&PERSON_REF, &WALL_TIME, &MEASURE];

fn groups() -> [(&'static Kit, &'static [Col], &'static [Col]); 3] {
    [
        (&PERSON_REF, &PR_REQ, &PR_OPT),
        (&WALL_TIME, &WT_REQ, &WT_OPT),
        (&MEASURE, &ME_REQ, &ME_OPT),
    ]
}

fn table(cols: Vec<Col>) -> Table {
    Table {
        name: "t",
        cols: Box::leak(cols.into_boxed_slice()),
        constraints: &[],
        indexes: &[],
    }
}

#[test]
fn every_kit_of_fs_types_has_a_test() {
    assert_eq!(TESTED.len(), ALL.len(), "a new kit needs a line in TESTED");
    for (a, b) in TESTED.iter().zip(ALL) {
        assert_eq!(a.name, b.name);
    }
}

#[test]
fn a_group_holds_every_field_in_order() {
    for (kit, req, opt) in groups() {
        let both = [(req, Presence::Required), (opt, Presence::Optional)];
        for (cols, presence) in both {
            let mut all = vec![Col::req("id", Logical::Ref)];
            all.extend_from_slice(cols);
            let t = table(all);
            assert_eq!(
                check_group(&t, "p", kit, 1, presence),
                Ok(()),
                "{}",
                kit.name
            );
            assert_eq!(cols.len(), kit.fields.len());
        }
    }
}

#[test]
fn leaving_a_field_out_is_red() {
    for (kit, req, opt) in groups() {
        for (cols, presence) in [(req, Presence::Required), (opt, Presence::Optional)] {
            for i in 0..cols.len() {
                let mut v = cols.to_vec();
                v.remove(i);
                let want = format!("p_{}", kit.fields[i].name);
                let got = check_group(&table(v), "p", kit, 1, presence);
                assert_eq!(
                    got,
                    Err(GroupProblem::Missing(want)),
                    "{} field {i}",
                    kit.name
                );
            }
        }
    }
}

#[test]
fn swapping_two_fields_or_changing_a_type_is_red() {
    for (kit, req, _) in groups() {
        for i in 0..req.len() - 1 {
            let mut v = req.to_vec();
            v.swap(i, i + 1);
            let got = check_group(&table(v), "p", kit, 1, Presence::Required);
            assert!(
                matches!(got, Err(GroupProblem::Order(_))),
                "{} swap {i}",
                kit.name
            );
        }
        let mut v = req.to_vec();
        v[0].logical = Logical::Blob;
        let got = check_group(&table(v), "p", kit, 1, Presence::Required);
        assert!(matches!(got, Err(GroupProblem::Kind(_))), "{}", kit.name);
        let mut v = req.to_vec();
        v[0].null = !v[0].null;
        let got = check_group(&table(v), "p", kit, 1, Presence::Required);
        assert!(matches!(got, Err(GroupProblem::Null(_))), "{}", kit.name);
    }
}

#[test]
fn the_texts_of_the_const_builder_equal_the_run_time_text() {
    let adds: [(&[&str], &[Col]); 3] = [(&PR_ADD, &PR_OPT), (&WT_ADD, &WT_OPT), (&ME_ADD, &ME_OPT)];
    for (stmts, cols) in adds {
        assert_eq!(stmts.len(), cols.len());
        for (s, c) in stmts.iter().zip(cols) {
            assert_eq!(*s, format!("ALTER TABLE t ADD COLUMN {}", c.def()));
        }
    }
}

#[test]
fn the_group_rules_tie_the_required_fields_together() {
    assert_eq!(PR_CHECKS, ["CHECK ((p_id IS NULL) = (p_art IS NULL))"]);
    assert_eq!(
        WT_CHECKS,
        ["CHECK ((p_kind IS NULL) = (p_zone_assumed IS NULL))"]
    );
    assert_eq!(
        ME_CHECKS,
        [
            "CHECK ((p_value IS NULL) = (p_scale IS NULL))",
            "CHECK ((p_value IS NULL) = (p_unit IS NULL))"
        ]
    );
}

#[test]
fn the_words_of_a_person_art_are_the_ones_of_the_tables() {
    assert_eq!(PERSON_ART_WORDS, ART);
}

// Appending: a kit of version 1 and the same kit with one field appended in version 2.
const V1: Kit = Kit::new(
    "demo",
    "ADR 0098",
    "text/plain",
    &[
        KitField::new("a", B::Text, "ADR 0098").required(),
        KitField::new("b", B::Flag, "ADR 0098"),
    ],
);
const V2: Kit = Kit::new(
    "demo",
    "ADR 0098",
    "text/plain",
    &[
        KitField::new("a", B::Text, "ADR 0098").required(),
        KitField::new("b", B::Flag, "ADR 0098"),
        KitField::new("c", B::Date, "ADR 0098").since(2),
    ],
);
kit_cols!(PIN_V1 = V1, "p", Presence::Optional, 1);
kit_cols!(PIN_V2_AT_1 = V2, "p", Presence::Optional, 1);
kit_cols!(PIN_V2 = V2, "p", Presence::Optional, 2);
kit_add!(ADD_V2 = V2, "t", "p", 2);
kit_add!(ADD_V2_AT_1 = V2, "t", "p", 1);

#[test]
fn the_pin_keeps_the_old_group_and_appending_is_one_statement() {
    assert_eq!(PIN_V1.len(), 2);
    assert_eq!(PIN_V2_AT_1.len(), 2);
    assert_eq!(PIN_V2.len(), 3);
    assert_eq!(PIN_V2_AT_1[1].name, PIN_V1[1].name);
    assert_eq!(ADD_V2, ["ALTER TABLE t ADD COLUMN p_c INTEGER"]);
    assert_eq!(ADD_V2_AT_1.len(), 2);
    assert!(PIN_V2[2].null, "an appended column is always nullable");
    let both = join::<Col, 2, 1, 3>([PIN_V1[0], PIN_V1[1]], [PIN_V2[2]]);
    assert_eq!(both[2].name, "p_c");
}

/// S6: `join` starts from the first element that exists, so an empty FIRST side no longer indexes out of bounds.
#[test]
fn join_takes_an_empty_first_or_second_side() {
    const ONLY_SECOND: [u8; 2] = join::<u8, 0, 2, 2>([], [7, 8]);
    const ONLY_FIRST: [u8; 2] = join::<u8, 2, 0, 2>([1, 2], []);
    const BOTH: [u8; 3] = join::<u8, 1, 2, 3>([1], [2, 3]);
    assert_eq!(ONLY_SECOND, [7, 8]);
    assert_eq!(ONLY_FIRST, [1, 2]);
    assert_eq!(BOTH, [1, 2, 3]);
}
