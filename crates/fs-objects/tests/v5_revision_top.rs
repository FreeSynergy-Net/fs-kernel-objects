//! A revision that cannot rise is refused BEFORE anything is written: bump, touch, trash and untrash leave the row as it was.
#![cfg(feature = "v5")]

mod common_v5;

use common_v5::{actor, id, store};
use fs_kernel_types::{ObjectId, Revision};
use fs_objects::v5::envelope::{bump, insert, state, touch, trash, untrash};
use fs_objects::v5::{Conn, Error};

const T0: i64 = 1_794_823_200_000;
const TOP: u64 = i64::MAX as u64;

async fn at_the_top(c: &Conn<'_>) -> ObjectId {
    let o = id(T0);
    insert(c, o, "Note", "a", &actor(), T0).await.unwrap();
    c.exec(
        &format!("UPDATE objects SET rev = {TOP} WHERE id = ?"),
        vec![fs_objects::v5::codec::id_value(o)],
    )
    .await
    .unwrap();
    o
}

fn refused<T: std::fmt::Debug>(r: &Result<T, Error>) {
    assert!(matches!(r, Err(Error::Invalid(_))), "refused, got {r:?}");
}

#[tokio::test]
async fn bump_touch_and_trash_at_the_top_revision_refuse_and_change_nothing() {
    let s = store(&[]).await;
    let c = s.begin().await.unwrap();
    let o = at_the_top(&c).await;
    let before = format!("{:?}", state(&c, o).await.unwrap());
    refused(&bump(&c, o, Revision::read(TOP), Some("b"), T0 + 1).await);
    refused(&bump(&c, o, Revision::read(TOP), None, T0 + 1).await);
    refused(&touch(&c, o, Some("b"), T0 + 2).await);
    refused(&trash(&c, o, Revision::read(TOP), T0 + 3).await);
    assert_eq!(format!("{:?}", state(&c, o).await.unwrap()), before);
}

#[tokio::test]
async fn untrash_at_the_top_revision_refuses_and_leaves_the_trash_as_it_was() {
    let s = store(&[]).await;
    let c = s.begin().await.unwrap();
    let o = id(T0);
    insert(&c, o, "Note", "a", &actor(), T0).await.unwrap();
    trash(&c, o, Revision::read(1), T0 + 1).await.unwrap();
    c.exec(
        &format!("UPDATE objects SET rev = {TOP} WHERE id = ?"),
        vec![fs_objects::v5::codec::id_value(o)],
    )
    .await
    .unwrap();
    let before = format!("{:?}", state(&c, o).await.unwrap());
    refused(&untrash(&c, o, T0 + 2).await);
    assert_eq!(format!("{:?}", state(&c, o).await.unwrap()), before);
}
