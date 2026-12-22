//! The logical column kinds (§7a.2, logic lives in the object): the GOLDEN table of what every kind answers - its storage class, its stored label,
//! its `CREATE TABLE` column definition and its judgement of a set of values - frozen from the code before the kinds became objects. Pattern: Conformance kit
//! (golden master): the refactoring must not change one answer, byte for byte.
#![cfg(feature = "v5")]

use std::fmt::Write as _;

use fs_objects::v5::spec::{Col, Logical, Table};
use turso::Value;

const WORDS: &[&str] = &["a", "b"];

fn kinds() -> Vec<Logical> {
    vec![
        Logical::Int,
        Logical::FreeText,
        Logical::Real,
        Logical::Text,
        Logical::Bool,
        Logical::Utc,
        Logical::Local,
        Logical::Date,
        Logical::Zone,
        Logical::Blob,
        Logical::Ref,
        Logical::Iri,
        Logical::Enum(WORDS),
    ]
}

fn values() -> Vec<(&'static str, Value)> {
    vec![
        ("null", Value::Null),
        ("int0", Value::Integer(0)),
        ("int1", Value::Integer(1)),
        ("int2", Value::Integer(2)),
        ("int-1", Value::Integer(-1)),
        ("int86400", Value::Integer(86_400)),
        ("real1.5", Value::Real(1.5)),
        ("nan", Value::Real(f64::NAN)),
        ("inf", Value::Real(f64::INFINITY)),
        ("text-x", Value::Text("x".into())),
        ("text-a", Value::Text("a".into())),
        ("text-date", Value::Text("2026-12-22".into())),
        ("text-zone", Value::Text("Europe/Berlin".into())),
        ("text-custom-zone", Value::Text("/custom".into())),
        ("text-bad-zone", Value::Text("Nowhere/Land".into())),
        (
            "text-id",
            Value::Text("018f0000-0000-7000-8000-000000000001".into()),
        ),
        ("text-iri", Value::Text("https://example.org/a".into())),
        ("blob", Value::Blob(vec![1, 2])),
    ]
}

/// One line per (kind, value, null?) with the answer of `Col::check`, preceded by one line per kind with sql, label and the definition.
fn render() -> String {
    let table = Table {
        name: "t",
        cols: &[],
        constraints: &[],
        indexes: &[],
    };
    let mut out = String::new();
    for kind in kinds() {
        let req = Col::req("c", kind);
        writeln!(
            out,
            "{:?}: sql={} label={} def={}",
            kind,
            kind.sql(),
            kind.label(),
            req.def()
        )
        .unwrap();
        writeln!(out, "{:?}: opt def={}", kind, Col::opt("c", kind).def()).unwrap();
        for (name, v) in values() {
            for (flag, col) in [("req", req), ("opt", Col::opt("c", kind))] {
                let got = match col.check(&table, &v) {
                    Ok(()) => "ok".to_owned(),
                    Err(e) => format!("{e:?}"),
                };
                writeln!(out, "{kind:?} {name} {flag}: {got}").unwrap();
            }
        }
    }
    out
}

#[test]
fn every_kind_answers_exactly_what_it_answered_before_it_became_an_object() {
    let got = render();
    // A Windows checkout may turn the line ends of the golden file into CRLF; the answers are compared without them.
    let want = include_str!("v5_column_kinds.golden").replace("\r\n", "\n");
    assert_eq!(
        got, want,
        "a column kind changed an answer (regenerate only on purpose)"
    );
}

#[test]
#[ignore = "writes the golden file: cargo test --test v5_column_kinds -- --ignored write_golden"]
fn write_golden() {
    std::fs::write(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/v5_column_kinds.golden"),
        render(),
    )
    .unwrap();
}
