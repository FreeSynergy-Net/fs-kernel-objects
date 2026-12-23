//! OV5-4 of the S-8 batch: `list` (keyset) and `referencing`, with the reader's sight inside the query.
//! Pattern: Conformance kit (a row per promise: stable order on ties, no gap and no hidden count, trash left out, a bad column refused).
#![cfg(feature = "v5")]
#![allow(clippy::many_single_char_names)]

mod common_v5;

use common_v5::{NOTE, actor, id, store};
use fs_kernel_types::{BasicValue, ObjectId, PersonArt, PersonRef, Reference};
use fs_objects::v5::codec::id_value;
use fs_objects::v5::log::Kind;
use fs_objects::v5::{
    Error, Pointer, Put, RowWrite, Sight, Store, Unit, list, put_and_log, referencing,
};
use turso::Value;

const PT: Pointer<'static> = Pointer {
    table: &NOTE,
    object: "id",
    field: "object",
};
const T0: i64 = 1_794_823_200_000;

fn other() -> PersonRef {
    PersonRef {
        id: Reference::parse("urn:uuid:01927f00-0000-7000-8000-0000000000b2").unwrap(),
        art: PersonArt::Person,
        abzug: None,
    }
}

/// A note named `name` owned by `owner`, whose `object` column points at `target`.
async fn make(
    s: &Store,
    name: &str,
    owner: &PersonRef,
    target: Option<ObjectId>,
    tick: i64,
) -> ObjectId {
    let o = id(T0 + tick);
    let to = target.unwrap_or(o);
    put_and_log(
        s,
        &Unit {
            object: o,
            put: Put::Create { kind: "Note", name },
            activity: Kind::Create,
            actor: owner,
            now: T0 + tick,
            rows: vec![RowWrite {
                table: &NOTE,
                key: &["id"],
                values: vec![id_value(o), id_value(to), Value::Text("b".into())],
            }],
            changes: vec![],
            stamp: fs_objects::v5::Stamp::default(),
        },
    )
    .await
    .unwrap();
    o
}

async fn names(s: &Store, sight: &Sight, limit: usize) -> Vec<Vec<String>> {
    let c = s.read().await;
    let (mut out, mut after) = (Vec::new(), None);
    loop {
        let page = list(&c, "Note", sight, after.as_ref(), limit)
            .await
            .unwrap();
        out.push(page.items.iter().map(|i| i.name.clone()).collect());
        match page.next {
            Some(n) => after = Some(n),
            None => return out,
        }
    }
}

#[tokio::test]
async fn a_list_pages_in_name_order_and_equal_names_keep_a_stable_order() {
    let s = store(&[]).await;
    let a = actor();
    for (i, n) in ["pear", "apple", "apple", "fig", "apple"]
        .iter()
        .enumerate()
    {
        make(&s, n, &a, None, i64::try_from(i).unwrap()).await;
    }
    let pages = names(&s, &Sight::All, 2).await;
    assert_eq!(
        pages,
        [vec!["apple", "apple"], vec!["apple", "fig"], vec!["pear"]]
    );
    let c = s.read().await;
    let whole = list(&c, "Note", &Sight::All, None, 10).await.unwrap();
    assert!(whole.next.is_none());
    let ids: Vec<_> = whole.items.iter().map(|i| i.id).collect();
    let by_cursor: Vec<_> = {
        let (mut got, mut after) = (Vec::new(), None);
        loop {
            let p = list(&c, "Note", &Sight::All, after.as_ref(), 2)
                .await
                .unwrap();
            got.extend(p.items.iter().map(|i| i.id));
            match p.next {
                Some(n) => after = Some(n),
                None => break got,
            }
        }
    };
    assert_eq!(
        ids, by_cursor,
        "paging by cursor gives the same sequence as one page"
    );
}

#[tokio::test]
async fn the_sight_is_applied_before_the_limit_so_a_page_has_no_gap_and_no_hidden_count() {
    let s = store(&[]).await;
    let (a, b) = (actor(), other());
    for (i, (n, who)) in [
        ("a", &b),
        ("b", &b),
        ("c", &a),
        ("d", &b),
        ("e", &a),
        ("f", &a),
    ]
    .iter()
    .enumerate()
    {
        make(&s, n, who, None, i64::try_from(i).unwrap()).await;
    }
    let pages = names(&s, &Sight::Owners(vec![a.clone()]), 2).await;
    assert_eq!(
        pages,
        [vec!["c", "e"], vec!["f"]],
        "full pages of what the reader sees"
    );
    assert!(
        names(&s, &Sight::Owners(vec![]), 2)
            .await
            .iter()
            .all(Vec::is_empty)
    );
}

#[tokio::test]
async fn a_trashed_object_is_not_listed_and_a_kind_is_kept_apart() {
    let s = store(&[]).await;
    let a = actor();
    let gone = make(&s, "gone", &a, None, 0).await;
    make(&s, "kept", &a, None, 1).await;
    let c = s.begin().await.unwrap();
    fs_objects::v5::envelope::trash(&c, gone, fs_kernel_types::Revision::read(1), T0)
        .await
        .unwrap();
    c.finish(Ok(())).await.unwrap();
    assert_eq!(names(&s, &Sight::All, 5).await, [vec!["kept"]]);
    let r = s.read().await;
    let other_kind = list(&r, "Other", &Sight::All, None, 5).await.unwrap();
    assert_eq!(other_kind.items.len(), 0);
}

#[tokio::test]
async fn referencing_finds_the_objects_that_point_at_a_target_by_sight_and_pages_by_id() {
    let s = store(&[]).await;
    let (a, b) = (actor(), other());
    let target = make(&s, "target", &a, None, 0).await;
    let mine: Vec<_> = vec![
        target,
        make(&s, "m1", &a, Some(target), 1).await,
        make(&s, "m2", &a, Some(target), 2).await,
        make(&s, "m3", &a, Some(target), 4).await,
    ];
    make(&s, "theirs", &b, Some(target), 3).await;
    let elsewhere = make(&s, "x", &a, None, 5).await;
    let c = s.read().await;
    let sight = Sight::Owners(vec![a.clone()]);
    let (first, next) = referencing(&c, PT, target, &sight, None, 2).await.unwrap();
    assert_eq!(first, mine[..2]);
    let (rest, end) = referencing(&c, PT, target, &sight, next, 2).await.unwrap();
    assert_eq!(rest, mine[2..]);
    assert!(end.is_none());
    let (all, _) = referencing(&c, PT, target, &Sight::All, None, 10)
        .await
        .unwrap();
    assert_eq!(
        all.len(),
        5,
        "the target points at itself: it and three of mine, plus one of theirs"
    );
    assert!(!all.contains(&elsewhere));
}

#[tokio::test]
async fn referencing_refuses_a_column_that_is_not_a_reference() {
    let s = store(&[]).await;
    let c = s.read().await;
    let t = id(T0);
    for (obj, field) in [("id", "body"), ("nope", "object")] {
        let e = referencing(
            &c,
            Pointer {
                table: &NOTE,
                object: obj,
                field,
            },
            t,
            &Sight::All,
            None,
            5,
        )
        .await;
        assert!(matches!(e, Err(Error::Invalid(_))), "{obj}/{field}: {e:?}");
    }
}
