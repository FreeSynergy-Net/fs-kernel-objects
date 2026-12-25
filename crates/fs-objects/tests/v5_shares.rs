//! The share choice rows of a composite: written with the record, read back, gone with the record, one row per part.
#![cfg(feature = "v5")]

mod common_v5;

use common_v5::{actor, count, id, store};
use fs_object::{ShareRow, Word};
use fs_objects::v5::envelope::{delete_final, insert, trash};
use fs_objects::v5::shares::{apply, clear, replace, rows};
use fs_objects::v5::{Error, Store};

const T0: i64 = 1_794_823_200_000;

fn choice(slot: &str, seq: u32, shared: bool) -> ShareRow {
    ShareRow {
        slot: slot.to_owned(),
        seq,
        shared,
    }
}

async fn record(s: &Store, choices: &[ShareRow]) -> fs_kernel_types::ObjectId {
    let o = id(T0);
    let c = s.begin().await.unwrap();
    let r = async {
        insert(&c, o, "Contact", "c", &actor(), T0).await?;
        replace(&c, o, choices).await
    }
    .await;
    c.finish(r).await.unwrap();
    o
}

#[tokio::test]
async fn choices_are_written_with_the_record_and_a_replace_leaves_no_old_row() {
    let db = store(&[]).await;
    let all = [choice("name", 0, true), choice("nick", 1, false)];
    let o = record(&db, &all).await;
    let c = db.read().await;
    assert_eq!(rows(&c, o).await.unwrap(), all);
    drop(c);
    let tx = db.begin().await.unwrap();
    let r = replace(&tx, o, &all[..1]).await;
    tx.finish(r).await.unwrap();
    assert_eq!(count(&db, "object_share").await, 1);
}

#[tokio::test]
async fn the_same_part_twice_and_a_rollback_leave_nothing() {
    let db = store(&[]).await;
    let o = id(T0);
    let tx = db.begin().await.unwrap();
    let r: Result<(), Error> = async {
        insert(&tx, o, "Contact", "c", &actor(), T0).await?;
        replace(&tx, o, &[choice("name", 0, true), choice("name", 0, false)]).await
    }
    .await;
    assert!(tx.finish(r).await.is_err());
    assert_eq!(count(&db, "object_share").await, 0);
}

#[tokio::test]
async fn the_rows_go_with_the_final_delete_and_clear_removes_them() {
    let db = store(&[]).await;
    let o = record(&db, &[choice("name", 0, true)]).await;
    let tx = db.begin().await.unwrap();
    let r = clear(&tx, o).await;
    tx.finish(r).await.unwrap();
    assert_eq!(count(&db, "object_share").await, 0);
    let o = record(&db, &[choice("name", 0, true)]).await;
    let tx = db.begin().await.unwrap();
    let r = trash(&tx, o, fs_kernel_types::Revision::read(1), T0).await;
    tx.finish(r).await.unwrap();
    let d = common_v5::domain(&[]);
    let tx = db.begin().await.unwrap();
    let r = delete_final(&tx, &d, o).await;
    tx.finish(r).await.unwrap();
    assert_eq!(count(&db, "object_share").await, 0, "cascade");
}

#[tokio::test]
async fn the_words_decide_what_happens_to_the_choices() {
    let db = store(&[]).await;
    let one = [choice("name", 0, true)];
    let o = record(&db, &one).await;
    for (word, kept, left) in [
        (Word::Delete, &[][..], 1),
        (Word::Restore, &[][..], 1),
        (Word::Change, &[][..], 0),
    ] {
        let tx = db.begin().await.unwrap();
        let r = apply(&tx, o, word, kept).await;
        tx.finish(r).await.unwrap();
        assert_eq!(count(&db, "object_share").await, left, "{word:?}");
        let tx = db.begin().await.unwrap();
        let r = replace(&tx, o, &one).await;
        tx.finish(r).await.unwrap();
    }
    let tx = db.begin().await.unwrap();
    let r = apply(&tx, o, Word::Purge, &[]).await;
    tx.finish(r).await.unwrap();
    assert_eq!(
        count(&db, "object_share").await,
        0,
        "a purge clears the choices"
    );
}
