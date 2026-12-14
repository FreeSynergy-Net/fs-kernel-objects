//! Profile records, the rows (step 6): cut cases 11 (a failing write changes nothing, one `rev` per write, none for a no-op) and 12 (a file at
//! step 5 gets step 6 and keeps its rows; no blob column; an empty lock reason is refused), plus the keeping itself.
#![cfg(feature = "v5")]

mod common_setting;

use common_setting::{at, dir, file, mem};
use fs_kernel_objects::v5::setting::tables::{ALL, STEPS};
use fs_kernel_objects::v5::setting::{PlaceRow, Prim, RecordNode, ScopeRow, SettingRows, Writer};
use fs_kernel_objects::v5::{Domain, Step, Store, Table};
use turso::Value;

fn node(parent: Option<i64>, id: &str, values: &[(&str, &str)]) -> RecordNode {
    RecordNode {
        parent,
        id: id.into(),
        kind: "profile".into(),
        role: String::new(),
        values: values
            .iter()
            .map(|(p, t)| ((*p).into(), (*t).into()))
            .collect(),
    }
}

/// A tree of depth 2 called `name`.
fn tree(name: &str, mark: &str) -> Vec<RecordNode> {
    vec![
        node(None, name, &[("z", mark), ("a", "[1,2]")]),
        node(Some(0), "child", &[]),
        node(Some(1), "grandchild", &[("k", "{}")]),
        node(Some(0), "second", &[("k", "2")]),
    ]
}

async fn rows(s: &Store, sql: &str) -> Vec<Vec<Value>> {
    s.read().await.query(sql, Vec::new()).await.unwrap()
}

#[tokio::test]
async fn records_are_kept_by_subject_and_exact_name_with_one_step_back() {
    let s = mem().await;
    let r = SettingRows::new(&s).await.unwrap();
    r.put_record("settings", &tree("arbeit", "1"), at(1))
        .await
        .unwrap();
    r.put_record("settings", &tree("Arbeit", "1"), at(2))
        .await
        .unwrap();
    assert_eq!(
        r.records("settings").await.unwrap(),
        vec![tree("Arbeit", "1"), tree("arbeit", "1")]
    );
    assert_eq!(
        r.records("run").await.unwrap(),
        Vec::<Vec<RecordNode>>::new()
    );
    assert_eq!(r.record_earlier("settings", "arbeit").await.unwrap(), None);
    for mark in ["2", "3"] {
        r.put_record("settings", &tree("arbeit", mark), at(3))
            .await
            .unwrap();
    }
    let earlier = r.record_earlier("settings", "arbeit").await.unwrap();
    assert_eq!(earlier, Some(tree("arbeit", "2")));
    r.set_record_lock("settings", "arbeit", Some("why"))
        .await
        .unwrap();
    r.remove_record("settings", "arbeit").await.unwrap();
    r.remove_record("settings", "arbeit").await.unwrap();
    assert_eq!(
        r.records("settings").await.unwrap(),
        vec![tree("Arbeit", "1")]
    );
    let earlier = r.record_earlier("settings", "arbeit").await.unwrap();
    assert_eq!(earlier, Some(tree("arbeit", "3")));
    let lock = r.record_lock("settings", "arbeit").await.unwrap();
    assert_eq!(lock.as_deref(), Some("why"), "the lock outlives the record");
    r.set_record_lock("settings", "arbeit", None).await.unwrap();
    assert_eq!(r.record_lock("settings", "arbeit").await.unwrap(), None);
}

/// Case 11.
#[tokio::test]
async fn a_failing_write_changes_nothing_and_each_write_is_one_rev() {
    let s = mem().await;
    let r = SettingRows::new(&s).await.unwrap();
    assert_eq!(
        r.put_record("settings", &tree("p", "1"), at(1))
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        r.put_record("settings", &tree("p", "2"), at(2))
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        r.set_record_lock("settings", "p", Some("a")).await.unwrap(),
        3
    );
    assert_eq!(
        r.set_record_lock("settings", "p", Some("b")).await.unwrap(),
        4
    );
    // The second row is refused (its parent is not above it), after the earlier content was already moved.
    let bad = [node(None, "p", &[("z", "3")]), node(Some(1), "x", &[])];
    assert!(r.put_record("settings", &bad, at(3)).await.is_err());
    assert!(r.put_record("settings", &[], at(3)).await.is_err());
    assert!(
        r.set_record_lock("settings", "p", Some("  "))
            .await
            .is_err()
    );
    assert_eq!(r.rev().await.unwrap(), 4);
    assert_eq!(r.records("settings").await.unwrap(), vec![tree("p", "2")]);
    let earlier = r.record_earlier("settings", "p").await.unwrap();
    assert_eq!(earlier, Some(tree("p", "1")));
    assert_eq!(
        r.record_lock("settings", "p").await.unwrap().as_deref(),
        Some("b")
    );
    assert_eq!(r.remove_record("settings", "p").await.unwrap(), 5);
    // A no-op keeps the rev: an absent or already removed name, a lock that is not there.
    assert_eq!(r.remove_record("settings", "absent").await.unwrap(), 5);
    assert_eq!(r.remove_record("settings", "p").await.unwrap(), 5);
    assert_eq!(r.set_record_lock("settings", "p", None).await.unwrap(), 6);
    assert_eq!(r.set_record_lock("settings", "p", None).await.unwrap(), 6);
    assert_eq!(r.rev().await.unwrap(), 6);
}

/// Case 12.
#[tokio::test]
async fn a_file_at_step_5_gets_step_6_and_keeps_its_rows() {
    const SEVEN: &[Table] = ALL.split_at(7).0;
    const FIVE: &[Step] = STEPS.split_at(5).0;
    let before = Domain::new("settings", "five steps", SEVEN, FIVE);
    let d = dir();
    let p = file(&d);
    let path = p.to_str().unwrap();
    let values = "SELECT * FROM settings_value";
    let old = {
        let s = Store::open(path, 1).await.unwrap();
        s.register_domain(&before, 1).await.unwrap();
        s.read()
            .await
            .exec(
                "INSERT INTO settings_value (profile, scope, program, place, key, kind, v_int, changed) \
                 VALUES (0, 'general', '', 'profile', 'k', 'int', 3, 2)",
                Vec::new(),
            )
            .await
            .unwrap();
        rows(&s, values).await
    };
    let s = SettingRows::open(path, at(3)).await.unwrap();
    let version = "SELECT version FROM fs_domain WHERE prefix = 'settings'";
    assert_eq!(rows(&s, version).await, vec![vec![Value::Integer(7)]]);
    assert_eq!(rows(&s, values).await, old);
    let columns = "SELECT logical FROM fs_column WHERE tbl LIKE 'settings_record_%'";
    let logical = rows(&s, columns).await;
    assert_eq!(logical.len(), 19);
    assert!(!logical.contains(&vec![Value::Text("blob".into())]));
    let empty = "INSERT INTO settings_record_lock (subject, name, reason) VALUES ('s', 'n', ' ')";
    assert!(s.read().await.exec(empty, Vec::new()).await.is_err());
    let r = SettingRows::new(&s).await.unwrap();
    r.put(
        0,
        ScopeRow::General,
        PlaceRow::Profile,
        "k",
        Some(&Prim::Int(4)),
        Writer::default(),
        at(4),
    )
    .await
    .unwrap();
}
