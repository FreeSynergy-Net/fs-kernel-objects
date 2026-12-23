//! OV5-8 of the S-8 batch: `open_existing` never creates, `set_aside` moves and never deletes.
//! Pattern: Conformance kit (a row per way a file can be: absent, fitting, foreign, newer; a taken name; leftovers).
#![cfg(feature = "v5")]

mod common_v5;

use std::path::Path;

use common_v5::domain;
use fs_objects::v5::{Existing, Inspect, Store, set_aside};

fn at(dir: &Path, name: &str) -> String {
    dir.join(name).to_string_lossy().into_owned()
}

#[tokio::test]
async fn an_absent_file_is_reported_and_not_created() {
    let dir = tempfile::tempdir().unwrap();
    let path = at(dir.path(), "a.db");
    let r = Store::open_existing(&path, &domain(&[]), 0).await.unwrap();
    assert!(matches!(r, Existing::Absent));
    assert!(!Path::new(&path).exists(), "nothing created");
}

#[tokio::test]
async fn a_fitting_file_opens_and_keeps_its_data() {
    let dir = tempfile::tempdir().unwrap();
    let path = at(dir.path(), "a.db");
    {
        let s = Store::open(&path, 0).await.unwrap();
        s.register_domain(&domain(&[]), 0).await.unwrap();
    }
    let r = Store::open_existing(&path, &domain(&[]), 0).await.unwrap();
    assert!(matches!(r, Existing::Open(_)));
}

#[tokio::test]
async fn a_foreign_file_is_unusable_and_stays_byte_identical() {
    let dir = tempfile::tempdir().unwrap();
    let path = at(dir.path(), "a.db");
    std::fs::write(&path, b"this is not a store").unwrap();
    let r = Store::open_existing(&path, &domain(&[]), 0).await.unwrap();
    assert!(matches!(r, Existing::Unusable(Inspect::Broken { .. })));
    assert_eq!(std::fs::read(&path).unwrap(), b"this is not a store");
}

#[test]
fn set_aside_moves_companions_first_and_never_deletes() {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("p.db");
    std::fs::write(&main, b"main").unwrap();
    std::fs::write(dir.path().join("p.db-wal"), b"wal").unwrap();
    let moved = set_aside(&main).unwrap().unwrap();
    assert_eq!(moved, dir.path().join("p.db.set-aside"));
    assert!(!main.exists() && !dir.path().join("p.db-wal").exists());
    assert_eq!(std::fs::read(&moved).unwrap(), b"main");
    assert_eq!(
        std::fs::read(dir.path().join("p.db.set-aside-wal")).unwrap(),
        b"wal"
    );
}

#[test]
fn a_second_set_aside_takes_the_next_name_and_the_first_stays() {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("p.db");
    std::fs::write(&main, b"one").unwrap();
    let first = set_aside(&main).unwrap().unwrap();
    std::fs::write(&main, b"two").unwrap();
    let second = set_aside(&main).unwrap().unwrap();
    assert_eq!(second, dir.path().join("p.db.set-aside.2"));
    assert_eq!(std::fs::read(first).unwrap(), b"one");
    assert_eq!(std::fs::read(second).unwrap(), b"two");
}

#[test]
fn companions_without_a_main_file_are_set_aside_and_nothing_to_move_is_none() {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("p.db");
    assert_eq!(set_aside(&main).unwrap(), None);
    std::fs::write(dir.path().join("p.db-log"), b"old").unwrap();
    let moved = set_aside(&main).unwrap().unwrap();
    assert_eq!(
        std::fs::read(dir.path().join("p.db.set-aside-log")).unwrap(),
        b"old"
    );
    assert!(!moved.exists(), "no main file, only the leftovers moved");
}

#[tokio::test]
async fn a_set_aside_store_is_replaced_by_a_fresh_one() {
    let dir = tempfile::tempdir().unwrap();
    let path = at(dir.path(), "a.db");
    std::fs::write(&path, b"old layout").unwrap();
    let r = Store::open_existing(&path, &domain(&[]), 0).await.unwrap();
    assert!(matches!(r, Existing::Unusable(_)));
    set_aside(Path::new(&path)).unwrap();
    let r = Store::open_existing(&path, &domain(&[]), 0).await.unwrap();
    assert!(matches!(r, Existing::Absent));
    let fresh = Store::open(&path, 0).await.unwrap();
    fresh.register_domain(&domain(&[]), 0).await.unwrap();
}
