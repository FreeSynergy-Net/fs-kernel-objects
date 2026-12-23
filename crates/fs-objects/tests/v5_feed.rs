//! OV5-6 of the S-8 batch: the change feed. Pattern: Conformance kit (commit order with interleaved writers, resume at every cursor, sight before
//! limit, filters, wake after commit only).
#![cfg(feature = "v5")]
#![allow(clippy::many_single_char_names)]

mod common_v5;

use common_v5::{NOTE, actor, id, store};
use fs_kernel_types::{BasicValue, ObjectId, PersonArt, PersonRef, Reference, Revision};
use fs_objects::v5::codec::id_value;
use fs_objects::v5::feed::{Filter, changes};
use fs_objects::v5::log::Kind;
use fs_objects::v5::{Put, RowWrite, Sight, Store, Unit, put_and_log};
use turso::Value;

const T0: i64 = 1_794_823_200_000;

fn other() -> PersonRef {
    PersonRef {
        id: Reference::parse("urn:uuid:01927f00-0000-7000-8000-0000000000b2").unwrap(),
        art: PersonArt::Person,
        abzug: None,
    }
}

fn unit<'a>(o: ObjectId, put: Put<'a>, who: &'a PersonRef, tick: i64) -> Unit<'a> {
    Unit {
        object: o,
        put,
        activity: Kind::Create,
        actor: who,
        now: T0 + tick,
        rows: vec![RowWrite {
            table: &NOTE,
            key: &["id"],
            values: vec![id_value(o), id_value(o), Value::Text("b".into())],
        }],
        changes: vec![],
        stamp: fs_objects::v5::Stamp::default(),
    }
}

async fn create(s: &Store, name: &str, who: &PersonRef, tick: i64) -> ObjectId {
    let o = id(T0 + tick);
    let put = Put::Create { kind: "Note", name };
    put_and_log(s, &unit(o, put, who, tick)).await.unwrap();
    o
}

async fn all_ids(s: &Store, sight: &Sight, filter: &Filter, step: usize) -> Vec<String> {
    let c = s.read().await;
    let (mut out, mut cur) = (Vec::new(), None::<String>);
    loop {
        let p = changes(&c, cur.as_deref(), filter, sight, step)
            .await
            .unwrap();
        out.extend(p.items.iter().map(|i| i.activity.clone()));
        cur = p.cursor;
        if !p.more {
            return out;
        }
    }
}

#[tokio::test]
async fn interleaved_writers_are_read_once_each_in_commit_order_from_every_cursor() {
    let s = store(&[]).await;
    let (a, b) = (actor(), other());
    let (s1, s2) = (&s, &s);
    let ((), ()) = tokio::join!(
        async {
            for i in 0..6 {
                create(s1, "a", &a, i).await;
            }
        },
        async {
            for i in 0..6 {
                create(s2, "b", &b, 100 + i).await;
            }
        }
    );
    let whole = all_ids(&s, &Sight::All, &Filter::default(), 100).await;
    assert_eq!(whole.len(), 12);
    let mut sorted = whole.clone();
    sorted.sort();
    assert_eq!(whole, sorted, "id order is commit order");
    for step in [1, 2, 5] {
        assert_eq!(
            all_ids(&s, &Sight::All, &Filter::default(), step).await,
            whole,
            "step {step}"
        );
    }
    // resuming at EVERY cursor gives exactly the rest
    let c = s.read().await;
    for (i, cursor) in whole.iter().enumerate() {
        let p = changes(&c, Some(cursor), &Filter::default(), &Sight::All, 100)
            .await
            .unwrap();
        let got: Vec<_> = p.items.iter().map(|x| x.activity.clone()).collect();
        assert_eq!(got, whole[i + 1..], "resume at {i}");
    }
}

#[tokio::test]
async fn the_sight_is_applied_before_the_limit_so_pages_have_no_gap() {
    let s = store(&[]).await;
    let (a, b) = (actor(), other());
    for (i, who) in [&b, &b, &a, &b, &a, &a].iter().enumerate() {
        create(&s, "n", who, i64::try_from(i).unwrap()).await;
    }
    let c = s.read().await;
    let sight = Sight::Owners(vec![a.clone()]);
    let p1 = changes(&c, None, &Filter::default(), &sight, 2)
        .await
        .unwrap();
    assert_eq!(p1.items.len(), 2, "a full page of what the reader sees");
    assert!(p1.more);
    let p2 = changes(&c, p1.cursor.as_deref(), &Filter::default(), &sight, 2)
        .await
        .unwrap();
    assert_eq!(p2.items.len(), 1);
    assert!(!p2.more);
    let none = changes(&c, None, &Filter::default(), &Sight::Owners(vec![]), 5)
        .await
        .unwrap();
    assert_eq!(none.items.len(), 0);
    assert!(!none.more);
}

#[tokio::test]
async fn filters_pick_an_object_or_a_kind_and_an_empty_page_keeps_the_cursor() {
    let s = store(&[]).await;
    let a = actor();
    let o1 = create(&s, "one", &a, 0).await;
    create(&s, "two", &a, 1).await;
    let up = Put::Update {
        expect: Revision::read(1),
        name: None,
    };
    let mut u = unit(o1, up, &a, 2);
    u.activity = Kind::Update;
    put_and_log(&s, &u).await.unwrap();
    let c = s.read().await;
    let only = Filter {
        object: Some(o1),
        kind: None,
    };
    let p = changes(&c, None, &only, &Sight::All, 10).await.unwrap();
    assert_eq!(p.items.len(), 2);
    assert_eq!(p.items[1].kind, "Update");
    assert_eq!(p.items[1].stamp.revision, Some(Revision::read(2)));
    let kind = Filter {
        object: None,
        kind: Some("Update".into()),
    };
    let p = changes(&c, None, &kind, &Sight::All, 10).await.unwrap();
    assert_eq!(p.items.len(), 1);
    let last = p.cursor.clone().unwrap();
    let empty = changes(&c, Some(&last), &kind, &Sight::All, 10)
        .await
        .unwrap();
    assert_eq!(empty.items.len(), 0);
    assert_eq!(empty.cursor.as_deref(), Some(last.as_str()));
}

#[tokio::test]
async fn a_subscriber_wakes_after_a_commit_and_not_for_a_refused_unit() {
    let s = store(&[]).await;
    let mut rx = s.subscribe();
    let a = actor();
    let o = id(T0);
    let stale = Put::Update {
        expect: Revision::read(7),
        name: None,
    };
    assert!(put_and_log(&s, &unit(o, stale, &a, 0)).await.is_err());
    assert!(!rx.has_changed().unwrap(), "a refused unit wakes nobody");
    create(&s, "n", &a, 1).await;
    rx.changed().await.unwrap();
    let c = s.read().await;
    let p = changes(&c, None, &Filter::default(), &Sight::All, 10)
        .await
        .unwrap();
    assert_eq!(p.items.len(), 1, "the woken reader finds the activity");
    let _ =
        Reference::parse("urn:uuid:01927f00-0000-7000-8000-0000000000b2").map(|r| r.canonical());
}

/// The ids of the activities rise above what the STORE has seen, not only above what this process minted: a second writer process or a restart
/// with the clock behind must not mint an id below a reader's cursor.
#[tokio::test]
async fn an_activity_after_a_far_later_high_water_mark_still_shows_after_the_cursor() {
    let s = store(&[]).await;
    let a = actor();
    create(&s, "first", &a, 0).await;
    // another process wrote an activity ten hours "later" than this clock: the store's high-water mark says so
    let ahead = fs_objects::v5::new_id(T0 + 36_000_000).unwrap();
    let c = s.begin().await.unwrap();
    let sql = "INSERT INTO meta (key, value) VALUES ('activity_high', ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value";
    c.exec(
        sql,
        vec![Value::Text(fs_objects::v5::codec::id_text(ahead))],
    )
    .await
    .unwrap();
    c.finish(Ok(())).await.unwrap();
    let cursor = fs_objects::v5::codec::id_text(ahead);
    // a write now (clock one hour BEHIND the first write too) is minted above the mark
    create(&s, "second", &a, -3_600_000).await;
    let r = s.read().await;
    let p = changes(&r, Some(&cursor), &Filter::default(), &Sight::All, 10)
        .await
        .unwrap();
    assert_eq!(p.items.len(), 1, "the new activity is after the cursor");
    assert!(p.items[0].activity > cursor);
}

/// A high-water mark that does not read is a damaged store: the write is refused and nothing of the unit is written.
#[tokio::test]
async fn a_damaged_high_water_mark_refuses_the_write() {
    let s = store(&[]).await;
    let a = actor();
    create(&s, "first", &a, 0).await;
    let c = s.begin().await.unwrap();
    c.exec(
        "UPDATE meta SET value = 'not an id' WHERE key = 'activity_high'",
        vec![],
    )
    .await
    .unwrap();
    c.finish(Ok(())).await.unwrap();
    let o = id(T0 + 5);
    let put = Put::Create {
        kind: "Note",
        name: "second",
    };
    let r = put_and_log(&s, &unit(o, put, &a, 5)).await;
    assert!(
        matches!(r, Err(fs_objects::v5::Error::Unavailable(_))),
        "{r:?}"
    );
    let r = s.read().await;
    let p = changes(&r, None, &Filter::default(), &Sight::All, 10)
        .await
        .unwrap();
    assert_eq!(p.items.len(), 1, "the refused unit left no activity");
}
