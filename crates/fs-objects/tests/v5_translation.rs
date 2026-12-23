//! OV5-5 (language map): one language of a text field is one row (side table), tags in canonical case, rows follow their record.
//! Pattern: Conformance kit (a row per promise of the pair-1 decision of 23.12.).
#![cfg(feature = "v5")]
#![allow(clippy::many_single_char_names)]

mod common_v5;

use common_v5::{NOTE, actor, count, id, store};
use fs_kernel_types::Revision;
use fs_objects::v5::codec::id_value;
use fs_objects::v5::envelope;
use fs_objects::v5::log::{FieldChange, Kind};
use fs_objects::v5::log_codec::LogValue;
use fs_objects::v5::translation::{all, get, key, remove, set};
use fs_objects::v5::{Error, Put, RowWrite, Store, Unit, put_and_log};
use turso::Value;

const T0: i64 = 1_794_823_200_000;

async fn note(s: &Store) -> fs_kernel_types::ObjectId {
    let (o, a) = (id(T0), actor());
    let put = Put::Create {
        kind: "Note",
        name: "n",
    };
    let unit = Unit {
        object: o,
        put,
        activity: Kind::Create,
        actor: &a,
        now: T0,
        rows: vec![RowWrite {
            table: &NOTE,
            key: &["id"],
            values: vec![id_value(o), id_value(o), Value::Text("b".into())],
        }],
        changes: vec![],
        stamp: fs_objects::v5::Stamp::default(),
    };
    put_and_log(s, &unit).await.unwrap();
    o
}

#[test]
fn a_tag_is_stored_in_canonical_case_so_one_language_has_one_key() {
    assert_eq!(key("DE-ch").unwrap(), "de-CH");
    assert_eq!(key("de-CH").unwrap(), "de-CH");
    assert_eq!(key("EN").unwrap(), "en");
    assert_eq!(key("UND").unwrap(), "und");
    assert!(matches!(key("not a tag!"), Err(Error::Invalid(_))));
    assert!(matches!(key(""), Err(Error::Invalid(_))));
}

#[tokio::test]
async fn changing_one_language_writes_one_row_and_leaves_the_others() {
    let s = store(&[]).await;
    let o = note(&s).await;
    let c = s.begin().await.unwrap();
    set(&c, o, "title", "en", "Hello").await.unwrap();
    set(&c, o, "title", "de", "Hallo").await.unwrap();
    set(&c, o, "title", "und", "Hi").await.unwrap();
    c.finish(Ok(())).await.unwrap();
    let before = all(&s.read().await, o, "title").await.unwrap();
    assert_eq!(before.len(), 3);

    let c = s.begin().await.unwrap();
    let ch = set(&c, o, "title", "DE", "Guten Tag").await.unwrap();
    c.finish(Ok(())).await.unwrap();
    assert_eq!(ch.row_key.as_deref(), Some("de"));
    assert_eq!(ch.old, Some(LogValue::Text("Hallo".into())));
    assert_eq!(ch.new, Some(LogValue::Text("Guten Tag".into())));
    let after = all(&s.read().await, o, "title").await.unwrap();
    assert_eq!(
        count(&s, "object_translation").await,
        3,
        "no duplicate row for DE"
    );
    for (lang, value) in &before {
        if lang != "de" {
            assert!(
                after.contains(&(lang.clone(), value.clone())),
                "{lang} untouched"
            );
        }
    }
    assert_eq!(
        get(&s.read().await, o, "title", "de")
            .await
            .unwrap()
            .as_deref(),
        Some("Guten Tag")
    );
}

#[tokio::test]
async fn the_change_keeps_the_old_value_of_that_language_only_so_undo_restores_one_language() {
    let s = store(&[]).await;
    let o = note(&s).await;
    let c = s.begin().await.unwrap();
    set(&c, o, "title", "en", "Hello").await.unwrap();
    let to_de = set(&c, o, "title", "de", "Hallo").await.unwrap();
    let del = remove(&c, o, "title", "de").await.unwrap().unwrap();
    c.finish(Ok(())).await.unwrap();
    assert_eq!(to_de.old, None);
    assert_eq!(del.old, Some(LogValue::Text("Hallo".into())));
    assert_eq!(del.new, None);
    let _: FieldChange = del;
    let left = all(&s.read().await, o, "title").await.unwrap();
    assert_eq!(left, [("en".to_owned(), "Hello".to_owned())]);
    let c = s.begin().await.unwrap();
    assert!(remove(&c, o, "title", "fr").await.unwrap().is_none());
    c.finish(Ok(())).await.unwrap();
}

#[tokio::test]
async fn the_rows_follow_their_record_through_trash_restore_and_final_delete() {
    let s = store(&[]).await;
    let o = note(&s).await;
    let c = s.begin().await.unwrap();
    set(&c, o, "title", "en", "Hello").await.unwrap();
    envelope::trash(&c, o, Revision::read(1), T0).await.unwrap();
    c.finish(Ok(())).await.unwrap();
    assert_eq!(
        count(&s, "object_translation").await,
        1,
        "trash keeps the rows"
    );
    let c = s.begin().await.unwrap();
    envelope::untrash(&c, o, T0).await.unwrap();
    c.finish(Ok(())).await.unwrap();
    assert_eq!(
        all(&s.read().await, o, "title").await.unwrap().len(),
        1,
        "restore: still there"
    );
    let c = s.begin().await.unwrap();
    c.exec("DELETE FROM demo_note", vec![]).await.unwrap();
    c.exec("DELETE FROM objects WHERE id = ?", vec![id_value(o)])
        .await
        .unwrap();
    c.finish(Ok(())).await.unwrap();
    assert_eq!(
        count(&s, "object_translation").await,
        0,
        "final delete removes them by cascade"
    );
}

#[tokio::test]
async fn a_language_of_an_unknown_object_is_refused_and_a_bad_tag_writes_nothing() {
    let s = store(&[]).await;
    let ghost = id(T0);
    let c = s.begin().await.unwrap();
    let r = set(&c, ghost, "title", "en", "x").await;
    c.finish(Ok(())).await.ok();
    assert!(r.is_err());
    let o = note(&s).await;
    let c = s.begin().await.unwrap();
    assert!(matches!(
        set(&c, o, "title", "??", "x").await,
        Err(Error::Invalid(_))
    ));
    c.finish(Ok(())).await.unwrap();
    assert_eq!(count(&s, "object_translation").await, 0);
}
