//! OV5-5 part 2: a kit field of the basic type measure makes three typed columns, all NULL or all set; the stored pair orders correctly
//! through one helper and refuses an overflow. Pattern: Test Oracle over a kit made for the test (no released kit has a measure field yet
//! except `media_object`).

use std::cmp::Ordering;

use fs_kernel_types::kit::{Kit, KitField};
use fs_kernel_types::{BasicType as B, Measure};

use super::check::check_group;
use super::group::Presence;
use super::measure::Stored;
use crate::v5::spec::{Col, Logical, Table};
use crate::{kit_add, kit_checks, kit_cols};

const KIT: Kit = Kit::new(
    "sized",
    "test",
    "application/vnd.freesynergy.sized",
    &[
        KitField::new("label", B::Text, "test").required(),
        KitField::new("size", B::Measure, "https://schema.org/contentSize"),
        KitField::new("width", B::Measure, "https://schema.org/width").required(),
    ],
);

kit_cols!(OPT = KIT, "m", Presence::Optional, 1);
kit_cols!(REQ = KIT, "m", Presence::Required, 1);
kit_checks!(CHECKS = KIT, "m", 1);
kit_add!(ADD = KIT, "t", "m", 1);

fn names(cols: &[Col]) -> Vec<&str> {
    cols.iter().map(|c| c.name).collect()
}

#[test]
fn a_measure_field_makes_three_columns_in_order() {
    assert_eq!(
        names(&OPT),
        [
            "m_label",
            "m_size_value",
            "m_size_scale",
            "m_size_unit",
            "m_width_value",
            "m_width_scale",
            "m_width_unit"
        ]
    );
    assert_eq!(OPT[1].logical, Logical::Int);
    assert_eq!(OPT[3].logical, Logical::Text);
    assert!(
        REQ[4].logical == Logical::Int && !REQ[4].null,
        "a required measure is NOT NULL as a whole"
    );
    assert!(
        OPT.iter().all(|c| c.null),
        "an optional group is all nullable"
    );
}

#[test]
fn every_measure_is_all_or_none_within_itself_and_the_required_fields_together() {
    assert_eq!(ADD.len(), 7, "one ALTER per column");
    assert!(ADD[1].contains("ADD COLUMN m_size_value INTEGER"));
    assert!(ADD[3].contains("m_size_unit TEXT"));
    // required columns: label, width_value, width_scale, width_unit -> 3 pairs; plus 2 per measure field (size, width) = 4
    assert_eq!(CHECKS.len(), 3 + 4);
    assert!(
        CHECKS
            .iter()
            .any(|c| c.contains("m_size_value IS NULL) = (m_size_unit IS NULL"))
    );
}

#[test]
fn the_oracle_accepts_the_group_and_names_a_missing_part() {
    let mut cols = vec![Col::req("id", Logical::Ref)];
    cols.extend_from_slice(&OPT);
    let t = |c: Vec<Col>| Table {
        name: "t",
        cols: Box::leak(c.into_boxed_slice()),
        constraints: &[],
        indexes: &[],
    };
    assert_eq!(
        check_group(&t(cols.clone()), "m", &KIT, 1, Presence::Optional),
        Ok(())
    );
    cols.remove(3);
    assert!(check_group(&t(cols), "m", &KIT, 1, Presence::Optional).is_err());
}

fn stored(text: &str) -> Stored {
    let (v, u) = text.split_once(' ').unwrap();
    Stored::from_measure(&Measure::from_parts(v, u).unwrap())
}

#[test]
fn one_and_a_half_and_one_point_five_zero_store_the_same_pair() {
    assert_eq!(stored("1.50 ucum:g"), stored("1.5 ucum:g"));
    assert_eq!(stored("1.5 ucum:g").value, 15);
    assert_eq!(stored("1.5 ucum:g").scale, 1);
    assert_eq!(stored("3.00 ucum:g").scale, 0);
    let back = stored("1.50 ucum:g").to_measure().unwrap();
    assert_eq!(back.to_parts().0, "1.5");
}

#[test]
fn values_of_different_scales_order_by_their_number_not_by_their_value_column() {
    let (a, b) = (stored("1.5 ucum:g"), stored("1.25 ucum:g"));
    assert!(a.value < b.value, "the raw columns sort wrong: 15 < 125");
    assert_eq!(a.compare(&b).unwrap(), Ordering::Greater);
    assert_eq!(b.compare(&a).unwrap(), Ordering::Less);
    assert_eq!(a.compare(&stored("1.50 ucum:g")).unwrap(), Ordering::Equal);
    assert!(
        a.compare(&stored("1.5 ucum:kg")).is_err(),
        "different units do not compare"
    );
}

#[test]
fn a_common_scale_that_overflows_is_refused_never_wrapped() {
    let big = Stored {
        value: i64::MAX / 2,
        scale: 0,
        unit: "ucum:g".into(),
    };
    let fine = stored("0.000000000000000001 ucum:g");
    assert!(big.compare(&fine).is_err());
    assert!(big.to_scale(1).is_err());
    assert_eq!(stored("2 ucum:g").to_scale(3).unwrap(), 2000);
    assert!(stored("2 ucum:g").to_scale(0).is_ok());
    assert!(
        stored("1.5 ucum:g").to_scale(0).is_err(),
        "never to a smaller scale"
    );
}

const ID: [Col; 1] = [Col::req("id", Logical::Ref)];
const ALL: [Col; 8] = super::group::join(ID, OPT);
const SIZED: Table = Table {
    name: "sized",
    cols: &ALL,
    constraints: &["PRIMARY KEY (id)"],
    indexes: &[],
};

#[tokio::test]
async fn the_engine_refuses_a_half_written_measure_and_keeps_a_whole_one() {
    use crate::v5::codec::{id_value, int, text};
    use crate::v5::store::Store;
    let s = Store::open(":memory:", 0).await.unwrap();
    let c = s.begin().await.unwrap();
    // the kit's own group rules go into the table definition as table constraints
    let mut t = SIZED;
    let rules: &'static [&'static str] = Box::leak(
        ["PRIMARY KEY (id)"]
            .into_iter()
            .chain(CHECKS.iter().copied())
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    );
    t.constraints = rules;
    c.run(&t.ddl()).await.unwrap();
    let id = |n: u8| id_value(crate::v5::new_id(1_700_000_000_000 + i64::from(n)).unwrap());
    let nul = || turso::Value::Null;
    let row = |n: u8, size: [turso::Value; 3], width: [turso::Value; 3]| {
        let mut v = vec![id(n), text("a")];
        v.extend(size);
        v.extend(width);
        v
    };
    let whole = || stored("1.5 ucum:g").values();
    // whole size, whole width: fine; no size at all: fine
    c.insert(&t, row(1, whole(), whole())).await.unwrap();
    c.insert(&t, row(2, [nul(), nul(), nul()], whole()))
        .await
        .unwrap();
    // a size with a value but no unit: the engine refuses (all or none)
    let half = [int(15), int(1), nul()];
    assert!(c.insert(&t, row(3, half, whole())).await.is_err());
    c.finish(Ok(())).await.ok();
}

#[tokio::test]
async fn a_find_ordered_by_a_measure_field_gives_1_25_before_1_5_through_the_helper_only() {
    use crate::v5::codec::{id_value, text};
    use crate::v5::store::Store;
    let s = Store::open(":memory:", 0).await.unwrap();
    let c = s.begin().await.unwrap();
    c.run(&SIZED.ddl()).await.unwrap();
    for (n, size) in [(1_i64, "1.5 ucum:g"), (2, "1.25 ucum:g"), (3, "0.5 ucum:g")] {
        let mut v = vec![
            id_value(crate::v5::new_id(1_700_000_000_000 + n).unwrap()),
            text("a"),
        ];
        v.extend(stored(size).values());
        v.extend([turso::Value::Null, turso::Value::Null, turso::Value::Null]);
        c.insert(&SIZED, v).await.unwrap();
    }
    let rows = c
        .query(
            "SELECT m_size_value, m_size_scale, m_size_unit FROM sized",
            Vec::new(),
        )
        .await
        .unwrap();
    let read: Vec<Stored> = rows.iter().map(|r| Stored::read(r, 0).unwrap()).collect();
    let by_raw_column = {
        let mut v = read.clone();
        v.sort_by_key(|m| m.value);
        v
    };
    assert_eq!(
        by_raw_column[2].value, 125,
        "the raw value column puts 1.25 last: that is the wrong answer"
    );
    let right = super::measure::sorted(read).unwrap();
    let order: Vec<_> = right
        .iter()
        .map(|m| m.to_measure().unwrap().to_parts().0)
        .collect();
    assert_eq!(order, ["0.5", "1.25", "1.5"]);
    // the read helpers of this layer take no measure column: a reference lookup refuses it
    let pointer = crate::v5::read::Pointer {
        table: &SIZED,
        object: "id",
        field: "m_size_value",
    };
    let target = crate::v5::new_id(1_700_000_000_099).unwrap();
    let refused =
        crate::v5::read::referencing(&c, pointer, target, &crate::v5::read::Sight::All, None, 5)
            .await;
    assert!(refused.is_err());
    c.finish(Ok(())).await.ok();
}
