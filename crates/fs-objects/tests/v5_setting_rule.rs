//! Program rules, the rows (step 7, SN-5): one `rev` per write and none for a no-op, a failing write changes nothing, a file at
//! step 6 gets step 7 and keeps its rows, and a program of six steps refuses a file of seven without touching it.
#![cfg(feature = "v5")]

mod common_setting;

use common_setting::{at, dir, file, invalid_is, mem};
use fs_kernel_objects::v5::setting::tables::{ALL, DOMAIN, STEPS};
use fs_kernel_objects::v5::setting::{Outcome, RuleKey, RuleRow, SettingRows};
use fs_kernel_objects::v5::{Domain, Error, Inspect, Step, Store, Table};
use turso::Value;

/// The domain as a program released with six steps knows it.
const TEN: &[Table] = ALL.split_at(10).0;
const SIX: &[Step] = STEPS.split_at(6).0;

fn older() -> Domain {
    Domain::new("settings", "six steps", TEN, SIX)
}

fn key(k: &str) -> RuleKey {
    RuleKey::new(k).unwrap()
}

async fn rows(s: &Store, sql: &str) -> Vec<Vec<Value>> {
    s.read().await.query(sql, Vec::new()).await.unwrap()
}

#[tokio::test]
async fn a_rule_is_kept_replaced_and_cleared_with_one_rev_per_change() {
    let s = mem().await;
    let r = SettingRows::new(&s).await.unwrap();
    assert_eq!(r.program_rules().await.unwrap(), Vec::new());
    let shared = &r;
    let set = |k, v| async move {
        let k = key(k);
        shared.set_program_rule(&k, v).await.unwrap()
    };
    assert_eq!(
        set("b", RuleRow::GlobalOnly).await,
        Outcome::Changed { rev: 1 }
    );
    assert_eq!(set("a", RuleRow::May).await, Outcome::Changed { rev: 2 });
    assert_eq!(set("a", RuleRow::May).await, Outcome::Same { rev: 2 });
    assert_eq!(
        set("a", RuleRow::GlobalOnly).await,
        Outcome::Changed { rev: 3 }
    );
    assert_eq!(set("a", RuleRow::May).await, Outcome::Changed { rev: 4 });
    assert_eq!(
        r.program_rules().await.unwrap(),
        vec![(key("a"), RuleRow::May), (key("b"), RuleRow::GlobalOnly)]
    );
    let gone = r.clear_program_rule(&key("b")).await.unwrap();
    assert_eq!(gone, Outcome::Changed { rev: 5 });
    let again = r.clear_program_rule(&key("b")).await.unwrap();
    assert_eq!(again, Outcome::Same { rev: 5 });
    assert_eq!(
        r.program_rules().await.unwrap(),
        vec![(key("a"), RuleRow::May)]
    );
    assert_eq!(r.rev().await.unwrap(), 5);
    assert_eq!(
        rows(&s, "SELECT key, rule FROM settings_program_rule").await,
        vec![vec![Value::Text("a".into()), Value::Text("may".into())]]
    );
}

#[tokio::test]
async fn a_failing_write_changes_nothing_and_the_table_is_closed() {
    assert!(invalid_is(
        &RuleKey::new(""),
        "settings_program_rule.key",
        "empty"
    ));
    let s = mem().await;
    let r = SettingRows::new(&s).await.unwrap();
    s.read()
        .await
        .exec("DELETE FROM settings_rev", Vec::new())
        .await
        .unwrap();
    // The row is written first, then the counter is missing: all of it is rolled back.
    assert!(r.set_program_rule(&key("a"), RuleRow::May).await.is_err());
    assert_eq!(r.program_rules().await.unwrap(), Vec::new());
    for bad in [
        "INSERT INTO settings_program_rule (key, rule) VALUES ('a', 'never')",
        "INSERT INTO settings_program_rule (key, rule) VALUES ('', 'may')",
    ] {
        assert!(s.read().await.exec(bad, Vec::new()).await.is_err(), "{bad}");
    }
}

#[tokio::test]
async fn a_file_at_step_6_gets_step_7_and_an_older_program_then_refuses_it() {
    let d = dir();
    let p = file(&d);
    let path = p.to_str().unwrap();
    let values = "SELECT * FROM settings_value";
    let old = {
        let s = Store::open(path, 1).await.unwrap();
        s.register_domain(&older(), 1).await.unwrap();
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
    {
        let s = SettingRows::open(path, at(3)).await.unwrap();
        let version = "SELECT version FROM fs_domain WHERE prefix = 'settings'";
        assert_eq!(rows(&s, version).await, vec![vec![Value::Integer(7)]]);
        assert_eq!(rows(&s, values).await, old);
        let r = SettingRows::new(&s).await.unwrap();
        r.set_program_rule(&key("k"), RuleRow::GlobalOnly)
            .await
            .unwrap();
    }
    assert_eq!(
        Store::inspect(path, &older()).await.unwrap(),
        Inspect::Newer { found: 7, known: 6 }
    );
    {
        let s = Store::open(path, 4).await.unwrap();
        assert_eq!(
            s.register_domain(&older(), 4).await,
            Err(Error::Newer {
                domain: "settings".into(),
                found: 7,
                known: 6
            })
        );
    }
    let s = SettingRows::open(path, at(5)).await.unwrap();
    let r = SettingRows::new(&s).await.unwrap();
    assert_eq!(
        r.program_rules().await.unwrap(),
        vec![(key("k"), RuleRow::GlobalOnly)]
    );
    assert_eq!(rows(&s, values).await, old);
    let looked = Store::inspect(path, &DOMAIN).await.unwrap();
    assert_eq!(looked, Inspect::Fits { found: 7 });
}
