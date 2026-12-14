//! Link rows of inline-text values (MT-2): written with the record in one transaction, replaced on update, gone with the
//! record, found again by address (optionally in one property); a rollback leaves no row.
#![cfg(feature = "v5")]

mod common_v5;

use common_v5::{actor, count, domain, id, store};
use fs_kernel_objects::v5::envelope::{delete_final, insert, trash, untrash};
use fs_kernel_objects::v5::links::{Backlinks, Link, LinkSlot, Rank};
use fs_kernel_objects::v5::{Error, Store};
use fs_kernel_types::value_kind::{PartName, ValueKindName};
use fs_kernel_types::{CheckedName, ObjectId, RecordAddress, RelativeTo, Revision};

const T0: i64 = 1_794_823_200_000;

fn addr(module: &str, id: &str) -> RecordAddress {
    RecordAddress::parse(&format!(
        "freesynergy://local/{module}?id=urn:uuid:01927f00-0000-7000-8000-00000000{id}"
    ))
    .unwrap()
}
fn place(id: &str) -> Link {
    Link::new(
        addr("fs-module-place", id),
        ValueKindName::parse("Location").unwrap(),
    )
    .unwrap()
}
fn prop(n: &str) -> PartName {
    PartName::parse(n).unwrap()
}
async fn record(s: &Store, links: &[(&str, Vec<Link>)]) -> ObjectId {
    let o = id(T0);
    let c = s.begin().await.unwrap();
    let r = async {
        insert(&c, o, "Event", "e", &actor(), T0).await?;
        for (p, l) in links {
            LinkSlot::new(o, prop(p)).replace(&c, l).await?;
        }
        Ok(())
    }
    .await;
    c.finish(r).await.unwrap();
    o
}
async fn who(store_: &Store, at: &RecordAddress, name: Option<&str>) -> Vec<ObjectId> {
    let conn = store_.read().await;
    let mut query = Backlinks::to(at.clone());
    if let Some(name) = name {
        query = query.in_property(prop(name));
    }
    query.records(&conn).await.unwrap()
}

#[tokio::test]
async fn written_with_the_record_and_found_by_address_and_property() {
    let s = store(&[]).await;
    let main = place("0001")
        .with_rank(Rank::Main)
        .with_relative_to(Some(RelativeTo::Start));
    let o = record(
        &s,
        &[
            ("title", vec![main.clone(), place("0002")]),
            ("note", vec![place("0001")]),
        ],
    )
    .await;
    assert_eq!(count(&s, "object_link").await, 3);
    let hh = addr("fs-module-place", "0001");
    assert_eq!(who(&s, &hh, None).await, vec![o], "each record once");
    assert_eq!(who(&s, &hh, Some("title")).await, vec![o]);
    assert_eq!(
        who(&s, &addr("fs-module-place", "0002"), Some("note")).await,
        Vec::<ObjectId>::new()
    );
    assert_eq!(
        who(&s, &addr("fs-module-place", "0003"), None).await,
        Vec::<ObjectId>::new()
    );
    let c = s.read().await;
    let back = LinkSlot::new(o, prop("title")).links(&c).await.unwrap();
    assert_eq!(back, vec![main, place("0002")], "order and parts kept");
}

#[tokio::test]
async fn an_update_replaces_the_rows_of_the_slot_only() {
    let s = store(&[]).await;
    let o = record(
        &s,
        &[
            ("title", vec![place("0001")]),
            ("note", vec![place("0003")]),
        ],
    )
    .await;
    let c = s.begin().await.unwrap();
    let r = LinkSlot::new(o, prop("title"))
        .replace(&c, &[place("0002"), place("0004")])
        .await;
    c.finish(r).await.unwrap();
    assert_eq!(
        who(&s, &addr("fs-module-place", "0001"), None).await,
        Vec::<ObjectId>::new()
    );
    assert_eq!(
        who(&s, &addr("fs-module-place", "0004"), None).await,
        vec![o]
    );
    assert_eq!(
        who(&s, &addr("fs-module-place", "0003"), None).await,
        vec![o]
    );
    assert_eq!(count(&s, "object_link").await, 3);
    let c = s.begin().await.unwrap();
    let r = LinkSlot::new(o, prop("title")).replace(&c, &[]).await;
    c.finish(r).await.unwrap();
    assert_eq!(
        count(&s, "object_link").await,
        1,
        "no link: the slot is cleared"
    );
}

#[tokio::test]
async fn the_final_delete_removes_the_rows_and_the_trash_hides_them() {
    let s = store(&[]).await;
    let o = record(&s, &[("title", vec![place("0001")])]).await;
    let hh = addr("fs-module-place", "0001");
    let c = s.begin().await.unwrap();
    let r = trash(&c, o, Revision(1), T0).await.map(|_| ());
    c.finish(r).await.unwrap();
    assert!(
        who(&s, &hh, None).await.is_empty(),
        "in the trash: not a backlink"
    );
    assert_eq!(
        count(&s, "object_link").await,
        1,
        "rows wait with the record"
    );
    let c = s.begin().await.unwrap();
    let r = untrash(&c, o, T0).await.map(|_| ());
    c.finish(r).await.unwrap();
    assert_eq!(who(&s, &hh, None).await, vec![o], "back again");
    let c = s.begin().await.unwrap();
    let r = async {
        trash(&c, o, Revision(3), T0).await?;
        delete_final(&c, &domain(&[]), o).await
    }
    .await;
    c.finish(r).await.unwrap();
    assert_eq!(count(&s, "object_link").await, 0);
}

#[tokio::test]
async fn a_rollback_leaves_no_row_and_keeps_the_old_ones() {
    let s = store(&[]).await;
    let o = record(&s, &[("title", vec![place("0001")])]).await;
    let c = s.begin().await.unwrap();
    let r = async {
        LinkSlot::new(o, prop("title"))
            .replace(&c, &[place("0002")])
            .await?;
        Err::<(), _>(Error::Unavailable("the record write failed".into()))
    }
    .await;
    assert!(c.finish(r).await.is_err());
    assert_eq!(
        who(&s, &addr("fs-module-place", "0001"), None).await,
        vec![o]
    );
    assert_eq!(
        who(&s, &addr("fs-module-place", "0002"), None).await,
        Vec::<ObjectId>::new()
    );
    // a new record that fails: no envelope, no link row
    let fresh = id(T0 + 1);
    let c = s.begin().await.unwrap();
    let r = async {
        insert(&c, fresh, "Event", "n", &actor(), T0).await?;
        LinkSlot::new(fresh, prop("title"))
            .replace(&c, &[place("0003")])
            .await?;
        Err::<(), _>(Error::Unavailable("late failure".into()))
    }
    .await;
    assert!(c.finish(r).await.is_err());
    assert_eq!(count(&s, "object_link").await, 1);
}

#[tokio::test]
async fn a_link_of_a_record_that_does_not_exist_is_refused() {
    let s = store(&[]).await;
    let c = s.begin().await.unwrap();
    let r = LinkSlot::new(id(T0), prop("title"))
        .replace(&c, &[place("0001")])
        .await;
    assert!(matches!(c.finish(r).await, Err(Error::Invalid(_))));
    assert_eq!(count(&s, "object_link").await, 0);
}

#[test]
fn link_refuses_a_basic_kind() {
    let basic = ValueKindName::parse("text").unwrap();
    assert!(basic.as_whole().is_none(), "text is a basic kind");
    assert!(Link::new(addr("fs-module-place", "0001"), basic).is_err());
}
