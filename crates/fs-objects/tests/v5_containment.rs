//! "Contained in" (head 1): a move is one row and one activity, a cycle is refused, the order key and the depth cap are data and bounded.
#![cfg(feature = "v5")]

#[path = "common_containment/mod.rs"]
mod common_containment;
mod common_v5;

use common_containment::{Host, make, moves_of, put, reason, rows};
use common_v5::store;
use fs_kernel_types::ObjectId;
use fs_objects::v5::containment::{Limits, Position, children, container_of};

#[tokio::test]
async fn a_moved_book_keeps_its_id_and_history_and_the_move_is_one_row_and_one_activity() {
    let s = store(&[]).await;
    let (host, lim) = (Host::default(), Limits::default());
    let (a, b, book) = (
        make(&s, "Shelf").await,
        make(&s, "Shelf").await,
        make(&s, "Book").await,
    );
    let pages: Vec<ObjectId> = {
        let mut v = Vec::new();
        for _ in 0..300 {
            v.push(make(&s, "Page").await);
        }
        v
    };
    put(&s, &host, &lim, book, Some(a), Position::Last)
        .await
        .unwrap();
    for p in &pages {
        put(&s, &host, &lim, *p, Some(book), Position::Last)
            .await
            .unwrap();
    }
    let before = rows(&s).await;
    let moved = put(&s, &host, &lim, book, Some(b), Position::First)
        .await
        .unwrap();
    assert_eq!(moved.from, Some(a));
    let after = rows(&s).await;
    let changed = before.iter().zip(&after).filter(|(x, y)| x != y).count();
    assert_eq!(changed, 1, "a move of 300 pages writes exactly one row");
    assert_eq!(moves_of(&s, book).await, 2, "one Move activity per move");
    assert_eq!(
        moves_of(&s, pages[0]).await,
        1,
        "the pages' history is untouched"
    );
    let c = s.read().await;
    assert_eq!(container_of(&c, pages[7]).await.unwrap(), Some(book));
    assert_eq!(container_of(&c, book).await.unwrap(), Some(b));
}

#[tokio::test]
async fn a_cycle_is_refused_also_through_levels_and_a_self_parent() {
    let s = store(&[]).await;
    let (host, lim) = (Host::default(), Limits::default());
    let (a, b, c3) = (
        make(&s, "Shelf").await,
        make(&s, "Shelf").await,
        make(&s, "Shelf").await,
    );
    put(&s, &host, &lim, b, Some(a), Position::Last)
        .await
        .unwrap();
    put(&s, &host, &lim, c3, Some(b), Position::Last)
        .await
        .unwrap();
    for (child, parent) in [(a, c3), (a, b), (a, a)] {
        let e = put(&s, &host, &lim, child, Some(parent), Position::Last)
            .await
            .unwrap_err();
        assert_eq!(reason(&e), "cycle");
    }
    assert_eq!(rows(&s).await.len(), 2, "nothing was written by a refusal");
}

#[tokio::test]
async fn the_order_key_is_sparse_stable_and_bounded() {
    let s = store(&[]).await;
    let (host, lim) = (Host::default(), Limits::default());
    let shelf = make(&s, "Shelf").await;
    let (first, last) = (make(&s, "Book").await, make(&s, "Book").await);
    put(&s, &host, &lim, first, Some(shelf), Position::Last)
        .await
        .unwrap();
    put(&s, &host, &lim, last, Some(shelf), Position::Last)
        .await
        .unwrap();
    // 40 inserts right after `first`: each takes the slot between `first` and its old neighbour, one row each.
    let mut in_order = vec![first];
    for _ in 0..40 {
        let b = make(&s, "Book").await;
        put(&s, &host, &lim, b, Some(shelf), Position::After(first))
            .await
            .unwrap();
        in_order.insert(1, b);
    }
    in_order.push(last);
    let c = s.read().await;
    assert_eq!(children(&c, &host, Some(shelf)).await.unwrap(), in_order);
    drop(c);
    // A key over the bound is refused, never stored: with a 2-byte bound the second sibling already has no room.
    let tight = Limits::new(32, 2).unwrap();
    let t = make(&s, "Shelf").await;
    let mut refused = None;
    for _ in 0..10 {
        let b = make(&s, "Book").await;
        if let Err(e) = put(&s, &host, &tight, b, Some(t), Position::First).await {
            refused = Some(reason(&e));
            break;
        }
    }
    assert_eq!(refused.as_deref(), Some("key-too-long"));
}

#[tokio::test]
async fn the_depth_cap_is_data_only_lowered_and_an_old_deeper_tree_stays_readable() {
    assert!(Limits::new(Limits::DEPTH_CEILING + 1, 64).is_err());
    assert!(Limits::new(0, 64).is_err());
    let s = store(&[]).await;
    let host = Host::default();
    let deep = Limits::default();
    let mut chain = vec![make(&s, "Shelf").await];
    put(&s, &host, &deep, chain[0], None, Position::Last)
        .await
        .unwrap();
    for _ in 0..5 {
        let n = make(&s, "Shelf").await;
        put(&s, &host, &deep, n, chain.last().copied(), Position::Last)
            .await
            .unwrap();
        chain.push(n);
    }
    let low = Limits::new(3, 64).unwrap();
    let extra = make(&s, "Shelf").await;
    let e = put(
        &s,
        &host,
        &low,
        extra,
        chain.last().copied(),
        Position::Last,
    )
    .await
    .unwrap_err();
    assert_eq!(reason(&e), "too-deep");
    let c = s.read().await;
    assert_eq!(
        children(&c, &host, Some(chain[4])).await.unwrap(),
        vec![chain[5]]
    );
    // moving the whole deep chain under another shelf counts its height: 6 levels + 1 > 3
    drop(c);
    let top = make(&s, "Shelf").await;
    let e = put(&s, &host, &low, chain[0], Some(top), Position::Last)
        .await
        .unwrap_err();
    assert_eq!(reason(&e), "too-deep");
}
