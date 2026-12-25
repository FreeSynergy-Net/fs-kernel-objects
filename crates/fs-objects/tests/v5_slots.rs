//! The slot rows of a composite: written with the record, read back in order, gone with the record, one value column per part,
//! and a stored row that breaks the shape is refused by the table itself.
#![cfg(feature = "v5")]

mod common_v5;

use common_v5::{actor, count, id, store};
use fs_object::{SlotRow, SlotValue};
use fs_objects::v5::envelope::{delete_final, insert, trash};
use fs_objects::v5::slots::{clear, replace, rows};
use fs_objects::v5::{Error, Store};

const T0: i64 = 1_794_823_200_000;

fn part(slot: &str, kind: &str, text: &str) -> SlotRow {
    SlotRow {
        slot: slot.to_owned(),
        kind: kind.to_owned(),
        kind_version: 1,
        value: SlotValue::Text(text.to_owned()),
    }
}

async fn record(s: &Store, parts: &[SlotRow]) -> fs_kernel_types::ObjectId {
    let o = id(T0);
    let c = s.begin().await.unwrap();
    let r = async {
        insert(&c, o, "Contact", "c", &actor(), T0).await?;
        replace(&c, o, parts).await
    }
    .await;
    c.finish(r).await.unwrap();
    o
}

#[tokio::test]
async fn parts_are_written_with_the_record_and_read_back_in_order() {
    let db = store(&[]).await;
    let parts = [
        part("name", "name", "Ada"),
        part("phones", "phone-number", "+4930"),
        part("phones", "phone-number", "+4931"),
    ];
    let o = record(&db, &parts).await;
    let c = db.read().await;
    assert_eq!(rows(&c, o).await.unwrap(), parts);
    // a replace takes the new parts and leaves no old row
    drop(c);
    let tx = db.begin().await.unwrap();
    let r = replace(&tx, o, &parts[..1]).await;
    tx.finish(r).await.unwrap();
    let c = db.read().await;
    assert_eq!(rows(&c, o).await.unwrap(), parts[..1]);
    drop(c);
    assert_eq!(count(&db, "object_slot").await, 1);
}

#[tokio::test]
async fn a_reference_is_kept_as_an_id_and_its_kind_and_a_rollback_leaves_nothing() {
    let db = store(&[]).await;
    let target = fs_object::ObjectId::new();
    let reference = SlotRow {
        slot: "home".to_owned(),
        kind: "address".to_owned(),
        kind_version: 2,
        value: SlotValue::Ref {
            id: target,
            kind: "address".to_owned(),
        },
    };
    let o = record(&db, std::slice::from_ref(&reference)).await;
    let c = db.read().await;
    assert_eq!(rows(&c, o).await.unwrap(), [reference]);
    drop(c);
    // a failed write leaves no row
    let o2 = id(T0);
    let tx = db.begin().await.unwrap();
    let r: Result<(), Error> = async {
        insert(&tx, o2, "Contact", "c", &actor(), T0).await?;
        replace(&tx, o2, &[part("name", "name", "Bea")]).await?;
        Err(Error::Unavailable("stop".into()))
    }
    .await;
    assert!(tx.finish(r).await.is_err());
    assert_eq!(count(&db, "object_slot").await, 1);
}

#[tokio::test]
async fn the_rows_go_with_the_final_delete_and_an_empty_plan_clears_them() {
    let db = store(&[]).await;
    let o = record(&db, &[part("name", "name", "Ada")]).await;
    let tx = db.begin().await.unwrap();
    let r = clear(&tx, o).await;
    tx.finish(r).await.unwrap();
    assert_eq!(count(&db, "object_slot").await, 0);
    let o = record(&db, &[part("name", "name", "Cy")]).await;
    let tx = db.begin().await.unwrap();
    let r = trash(&tx, o, fs_kernel_types::Revision::read(1), T0).await;
    tx.finish(r).await.unwrap();
    let d = common_v5::domain(&[]);
    let tx = db.begin().await.unwrap();
    let r = delete_final(&tx, &d, o).await;
    tx.finish(r).await.unwrap();
    assert_eq!(count(&db, "object_slot").await, 0, "cascade");
}

#[tokio::test]
async fn the_table_refuses_a_row_with_two_values_or_none_or_a_reference_without_its_kind() {
    let db = store(&[]).await;
    let o = record(&db, &[]).await;
    for sql in [
        "INSERT INTO object_slot (object, slot, seq, ord, kind, kind_version) SELECT id, 'a', 0, 0, 'k', 1 FROM objects",
        "INSERT INTO object_slot (object, slot, seq, ord, kind, kind_version, value_text, value_ref, value_ref_kind) \
         SELECT id, 'a', 0, 0, 'k', 1, 't', id, 'k' FROM objects",
        "INSERT INTO object_slot (object, slot, seq, ord, kind, kind_version, value_ref) SELECT id, 'a', 0, 0, 'k', 1, id FROM objects",
    ] {
        let tx = db.begin().await.unwrap();
        let r = tx.exec(sql, Vec::new()).await.map(|_| ());
        assert!(tx.finish(r).await.is_err(), "{sql}");
    }
    assert_eq!(count(&db, "object_slot").await, 0);
    let _ = o;
}

#[tokio::test]
async fn a_reference_to_an_absent_trashed_or_foreign_target_reads_as_gone_and_its_row_stays() {
    let db = store(&[]).await;
    let target = id(T0);
    let c = db.begin().await.unwrap();
    let r = insert(&c, target, "address", "a", &actor(), T0).await;
    c.finish(r).await.unwrap();
    let reference = |id: fs_kernel_types::ObjectId, kind: &str| SlotRow {
        slot: "home".to_owned(),
        kind: kind.to_owned(),
        kind_version: 1,
        value: SlotValue::Ref {
            id: fs_object::ObjectId::from_uuid(uuid::Uuid::from_bytes(id.0)).unwrap(),
            kind: kind.to_owned(),
        },
    };
    let live = reference(target, "address");
    let c = db.read().await;
    assert!(!fs_objects::v5::slots::gone(&c, &live).await.unwrap());
    assert!(
        fs_objects::v5::slots::gone(&c, &reference(target, "person"))
            .await
            .unwrap(),
        "an object of another kind than the slot's target reads as gone"
    );
    assert!(
        !fs_objects::v5::slots::gone(&c, &part("name", "name", "x"))
            .await
            .unwrap(),
        "a part that is no reference is never gone"
    );
    drop(c);
    let tx = db.begin().await.unwrap();
    let r = trash(&tx, target, fs_kernel_types::Revision::read(1), T0).await;
    tx.finish(r).await.unwrap();
    let c = db.read().await;
    assert!(
        fs_objects::v5::slots::gone(&c, &live).await.unwrap(),
        "trashed"
    );
    let absent = reference(id(T0 + 1), "address");
    assert!(
        fs_objects::v5::slots::gone(&c, &absent).await.unwrap(),
        "absent"
    );
}
