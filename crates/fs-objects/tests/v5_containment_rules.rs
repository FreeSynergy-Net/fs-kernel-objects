//! "Contained in" (head 1): the rights, the accepted kinds, the listing without a hidden count, and a container that still holds objects.
#![cfg(feature = "v5")]

#[path = "common_containment/mod.rs"]
mod common_containment;
mod common_v5;

use common_containment::{Host, T0, make, put, reason, rows};
use common_v5::{count, store};
use fs_objects::v5::Error;
use fs_objects::v5::containment::{Limits, Position, children};
use fs_objects::v5::envelope::{delete_final, trash};

#[tokio::test]
async fn rights_kinds_and_the_listing() {
    let s = store(&[]).await;
    let lim = Limits::default();
    let open = Host::default();
    let (shelf, other, book, page) = (
        make(&s, "Shelf").await,
        make(&s, "Shelf").await,
        make(&s, "Book").await,
        make(&s, "Page").await,
    );
    put(&s, &open, &lim, book, Some(shelf), Position::Last)
        .await
        .unwrap();
    // a Page does not sit on a Shelf; a Shelf does not sit in a Book (fail closed: the kind names the kinds)
    let e = put(&s, &open, &lim, page, Some(shelf), Position::Last)
        .await
        .unwrap_err();
    assert_eq!(reason(&e), "kind-not-accepted");
    let e = put(&s, &open, &lim, other, Some(book), Position::Last)
        .await
        .unwrap_err();
    assert_eq!(reason(&e), "kind-not-accepted");
    // three refusals: no write right on the child, on the new container, on the old container
    for (host, what) in [
        (
            Host {
                read_only: [book].into(),
                ..Host::default()
            },
            "child",
        ),
        (
            Host {
                read_only: [other].into(),
                ..Host::default()
            },
            "new container",
        ),
        (
            Host {
                read_only: [shelf].into(),
                ..Host::default()
            },
            "old container",
        ),
    ] {
        let e = put(&s, &host, &lim, book, Some(other), Position::Last)
            .await
            .unwrap_err();
        assert_eq!(reason(&e), "not-allowed", "{what}");
    }
    assert_eq!(rows(&s).await.len(), 1, "no refusal wrote anything");
    // the listing leaves out what the asker may not see, and has no count of it
    let hidden = make(&s, "Book").await;
    put(&s, &open, &lim, hidden, Some(shelf), Position::Last)
        .await
        .unwrap();
    let seer = Host {
        hidden: [hidden].into(),
        ..Host::default()
    };
    let c = s.read().await;
    assert_eq!(children(&c, &seer, Some(shelf)).await.unwrap(), vec![book]);
    assert_eq!(
        children(&c, &open, Some(shelf)).await.unwrap(),
        vec![book, hidden]
    );
}

#[tokio::test]
async fn a_container_that_still_holds_objects_is_not_deleted() {
    let s = store(&[]).await;
    let (host, lim) = (Host::default(), Limits::default());
    let (shelf, book) = (make(&s, "Shelf").await, make(&s, "Book").await);
    put(&s, &host, &lim, book, Some(shelf), Position::Last)
        .await
        .unwrap();
    let rev = fs_kernel_types::Revision::read(1);
    let c = s.begin().await.unwrap();
    let r = trash(&c, shelf, rev, T0).await;
    assert!(
        matches!(c.finish(r).await, Err(Error::Invalid(_))),
        "trash refused"
    );
    let c = s.begin().await.unwrap();
    let r = trash(&c, book, rev, T0).await;
    c.finish(r).await.unwrap();
    let c = s.begin().await.unwrap();
    let r = trash(&c, shelf, rev, T0).await;
    c.finish(r).await.unwrap();
    // the empty shelf is in the trash now; a row still names it, so its final delete is refused until the book is gone
    let d = common_v5::domain(&[]);
    let c = s.begin().await.unwrap();
    let r = delete_final(&c, &d, shelf).await;
    assert!(matches!(c.finish(r).await, Err(Error::Invalid(_))));
    assert_eq!(count(&s, "object_containment").await, 1);
}

#[tokio::test]
async fn an_id_is_no_way_to_find_out_whether_an_object_exists_or_is_hidden() {
    let db = store(&[]).await;
    let (lim, open) = (Limits::default(), Host::default());
    let (shelf, book) = (make(&db, "Shelf").await, make(&db, "Book").await);
    put(&db, &open, &lim, book, Some(shelf), Position::Last)
        .await
        .unwrap();
    let ghost = fs_objects::v5::new_id(T0).unwrap(); // an id that no object has
    let no_right = Host {
        read_only: [book].into(),
        ..Host::default()
    };
    // no right on an object that exists, a missing object and a missing container: ONE answer
    let first = put(&db, &no_right, &lim, book, Some(shelf), Position::Last).await;
    let second = put(&db, &open, &lim, ghost, Some(shelf), Position::Last).await;
    let third = put(&db, &open, &lim, book, Some(ghost), Position::Last).await;
    for r in [first, second, third] {
        assert_eq!(reason(&r.unwrap_err()), "not-allowed");
    }
    // a sibling the asker may not see answers like a sibling that is not there
    let hidden = make(&db, "Book").await;
    put(&db, &open, &lim, hidden, Some(shelf), Position::Last)
        .await
        .unwrap();
    let other = make(&db, "Book").await;
    let seer = Host {
        hidden: [hidden].into(),
        ..Host::default()
    };
    let over_hidden = put(
        &db,
        &seer,
        &lim,
        other,
        Some(shelf),
        Position::After(hidden),
    )
    .await;
    let over_ghost = put(&db, &seer, &lim, other, Some(shelf), Position::After(ghost)).await;
    assert_eq!(reason(&over_hidden.unwrap_err()), "unknown-sibling");
    assert_eq!(reason(&over_ghost.unwrap_err()), "unknown-sibling");
    // the listing of a container the asker may not see is empty, and so is the listing of one that is not there
    let blind = Host {
        hidden: [shelf].into(),
        ..Host::default()
    };
    let conn = db.read().await;
    assert_eq!(
        children(&conn, &blind, Some(shelf)).await.unwrap(),
        Vec::<fs_kernel_types::ObjectId>::new()
    );
}

#[tokio::test]
async fn one_unreadable_order_key_does_not_break_the_listing() {
    let db = store(&[]).await;
    let (lim, host) = (Limits::default(), Host::default());
    let shelf = make(&db, "Shelf").await;
    let (first, second) = (make(&db, "Book").await, make(&db, "Book").await);
    put(&db, &host, &lim, first, Some(shelf), Position::Last)
        .await
        .unwrap();
    put(&db, &host, &lim, second, Some(shelf), Position::Last)
        .await
        .unwrap();
    let tx = db.begin().await.unwrap();
    let r = tx
        .exec(
            "UPDATE object_containment SET order_key = 'zz-not-hex' WHERE child = ?",
            vec![fs_objects::v5::codec::id_value(first)],
        )
        .await;
    tx.finish(r).await.unwrap();
    let conn = db.read().await;
    assert_eq!(
        children(&conn, &host, Some(shelf)).await.unwrap(),
        vec![second, first]
    );
}
