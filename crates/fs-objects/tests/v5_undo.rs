//! OV5-7 of the S-8 batch: undo, redo and revert through the log, with the rule "the object moved on since".
//! Pattern: Conformance kit (a row per way an undo ends; the program's `Apply` writes the inverse into its own tables).
#![cfg(feature = "v5")]
#![allow(clippy::many_single_char_names)]

mod common_undo;
mod common_v5;

use common_undo::{T0, activities, apply, body, edit, make};
use common_v5::{actor, count, store};
use fs_kernel_types::Revision;
use fs_objects::v5::codec::get_text;
use fs_objects::v5::log::Kind;
use fs_objects::v5::translation;
use fs_objects::v5::undo::{revert, undo, undoable};
use fs_objects::v5::{Error, Put, Stamp, Unit, put_and_log};
use turso::Value;

#[tokio::test]
async fn undo_writes_the_inverse_bumps_the_revision_and_logs_an_undo_that_points_at_it() {
    let s = store(&[]).await;
    let o = make(&s).await;
    edit(&s, o, 1, "v1", "v2").await;
    let last = activities(&s, o).await.pop().unwrap();
    let rev = undo(&s, &last, &actor(), T0 + 2, &Stamp::default(), apply)
        .await
        .unwrap();
    assert_eq!(rev, Revision::read(3));
    assert_eq!(body(&s, o).await, "v1");
    let all = activities(&s, o).await;
    assert_eq!(all.len(), 3);
    let r = s
        .read()
        .await
        .query(
            "SELECT kind, target FROM activity WHERE id = ?",
            vec![Value::Text(all[2].clone())],
        )
        .await
        .unwrap();
    assert_eq!(get_text(&r[0], 0).unwrap(), "Undo");
    assert_eq!(get_text(&r[0], 1).unwrap(), last);
}

#[tokio::test]
async fn a_redo_is_the_undo_of_the_undo() {
    let s = store(&[]).await;
    let o = make(&s).await;
    edit(&s, o, 1, "v1", "v2").await;
    let upd = activities(&s, o).await.pop().unwrap();
    undo(&s, &upd, &actor(), T0 + 2, &Stamp::default(), apply)
        .await
        .unwrap();
    let the_undo = activities(&s, o).await.pop().unwrap();
    undo(&s, &the_undo, &actor(), T0 + 3, &Stamp::default(), apply)
        .await
        .unwrap();
    assert_eq!(body(&s, o).await, "v2");
}

#[tokio::test]
async fn an_undo_after_the_object_moved_on_is_refused_with_the_current_revision() {
    let s = store(&[]).await;
    let o = make(&s).await;
    edit(&s, o, 1, "v1", "v2").await;
    let first = activities(&s, o).await.pop().unwrap();
    edit(&s, o, 2, "v2", "v3").await;
    let before = count(&s, "activity").await;
    let r = undo(&s, &first, &actor(), T0 + 2, &Stamp::default(), apply).await;
    assert_eq!(
        r,
        Err(Error::Changed {
            current: Revision::read(3)
        })
    );
    assert_eq!(body(&s, o).await, "v3", "nothing was written");
    assert_eq!(count(&s, "activity").await, before);
    assert!(!undoable(&s.read().await, &first).await.unwrap());
}

#[tokio::test]
async fn a_creation_and_an_old_activity_without_a_revision_are_refused() {
    let s = store(&[]).await;
    let o = make(&s).await;
    let create = activities(&s, o).await.pop().unwrap();
    let r = undo(&s, &create, &actor(), T0, &Stamp::default(), apply).await;
    assert!(matches!(r, Err(Error::Invalid(_))));
    edit(&s, o, 1, "v1", "v2").await;
    let upd = activities(&s, o).await.pop().unwrap();
    let c = s.begin().await.unwrap();
    c.exec("UPDATE activity SET rev = NULL", vec![])
        .await
        .unwrap();
    c.finish(Ok(())).await.unwrap();
    let r = undo(&s, &upd, &actor(), T0, &Stamp::default(), apply).await;
    assert!(matches!(r, Err(Error::Invalid(_))));
    assert_eq!(body(&s, o).await, "v2");
}

#[tokio::test]
async fn a_revert_undoes_the_whole_chain_in_one_unit_and_refuses_a_chain_with_a_gap() {
    let s = store(&[]).await;
    let o = make(&s).await;
    edit(&s, o, 1, "v1", "v2").await;
    edit(&s, o, 2, "v2", "v3").await;
    let rev = revert(
        &s,
        o,
        Revision::read(1),
        &actor(),
        T0 + 2,
        &Stamp::default(),
        apply,
    )
    .await
    .unwrap();
    assert_eq!(body(&s, o).await, "v1");
    assert_eq!(rev, Revision::read(5), "two undo steps, each a revision");
    // a revert to the current revision or above is refused
    let r = revert(&s, o, rev, &actor(), T0, &Stamp::default(), apply).await;
    assert!(matches!(r, Err(Error::Invalid(_))));
    // a gap: remove the activity of revision 4, the chain is no longer whole
    let c = s.begin().await.unwrap();
    c.exec("DELETE FROM activity WHERE rev = 4", vec![])
        .await
        .unwrap();
    c.finish(Ok(())).await.unwrap();
    let r = revert(
        &s,
        o,
        Revision::read(3),
        &actor(),
        T0,
        &Stamp::default(),
        apply,
    )
    .await;
    assert!(matches!(r, Err(Error::Changed { .. })), "{r:?}");
    assert_eq!(body(&s, o).await, "v1");
}

#[tokio::test]
async fn undoing_a_language_change_restores_exactly_that_language() {
    let s = store(&[]).await;
    let o = make(&s).await;
    let c = s.begin().await.unwrap();
    translation::set(&c, o, "title", "en", "Hello")
        .await
        .unwrap();
    translation::set(&c, o, "title", "de", "Hallo")
        .await
        .unwrap();
    c.finish(Ok(())).await.unwrap();
    // one change of the German title only: the row is written through the helper, the unit logs the change it answered
    let c = s.begin().await.unwrap();
    let ch = translation::set(&c, o, "title", "de", "Guten Tag")
        .await
        .unwrap();
    c.finish(Ok(())).await.unwrap();
    let a = actor();
    let u = Unit {
        object: o,
        put: Put::Update {
            expect: Revision::read(1),
            name: None,
        },
        activity: Kind::Update,
        actor: &a,
        now: T0 + 1,
        rows: vec![],
        changes: vec![ch.clone()],
        stamp: Stamp::default(),
    };
    put_and_log(&s, &u).await.unwrap();
    let act = activities(&s, o).await.pop().unwrap();
    undo(&s, &act, &a, T0 + 2, &Stamp::default(), apply)
        .await
        .unwrap();
    let c = s.read().await;
    assert_eq!(
        translation::get(&c, o, "title", "de")
            .await
            .unwrap()
            .as_deref(),
        Some("Hallo")
    );
    assert_eq!(
        translation::get(&c, o, "title", "en")
            .await
            .unwrap()
            .as_deref(),
        Some("Hello")
    );
}

#[tokio::test]
async fn a_redacted_activity_is_not_undone_because_its_before_image_is_partial() {
    let s = store(&[]).await;
    let o = make(&s).await;
    edit(&s, o, 1, "v1", "v2").await;
    let upd = activities(&s, o).await.pop().unwrap();
    let c = s.begin().await.unwrap();
    c.exec("UPDATE activity SET redacted = 1", vec![])
        .await
        .unwrap();
    c.exec("DELETE FROM activity_change", vec![]).await.unwrap();
    c.finish(Ok(())).await.unwrap();
    let r = undo(&s, &upd, &actor(), T0, &Stamp::default(), apply).await;
    assert!(matches!(r, Err(Error::Invalid(_))), "{r:?}");
    let r = revert(
        &s,
        o,
        Revision::read(1),
        &actor(),
        T0,
        &Stamp::default(),
        apply,
    )
    .await;
    assert!(matches!(r, Err(Error::Invalid(_))), "{r:?}");
    assert!(!undoable(&s.read().await, &upd).await.unwrap());
    assert_eq!(body(&s, o).await, "v2");
    assert_eq!(activities(&s, o).await.len(), 2, "no Undo was logged");
}
