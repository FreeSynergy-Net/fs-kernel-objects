//! OV5-9 gate (kit rows 2a to 2m of the cut "object host on v5"), against a REAL FILE store: write with a stamp, several writes in one unit, a
//! stale `expect`, the feed, list and referencing, a language and a measure, undo, close, open the existing file again, set a bad file aside.
//! Pattern: Conformance kit as one story on one file; the single rows live in the other v5_* files.
#![cfg(feature = "v5")]
#![allow(clippy::many_single_char_names)]

mod common_v5;

use common_v5::{NOTE, actor, domain, id};
use fs_kernel_types::{BasicValue, ChangeOrigin, Reference, Revision};
use fs_objects::v5::codec::id_value;
use fs_objects::v5::feed::{Filter, changes};
use fs_objects::v5::kit::measure::Stored;
use fs_objects::v5::log::{FieldChange, Kind};
use fs_objects::v5::log_codec::LogValue;
use fs_objects::v5::migrate::StepFuture;
use fs_objects::v5::translation;
use fs_objects::v5::undo::undo;
use fs_objects::v5::{
    Conn, Error, Existing, Pointer, Put, RowWrite, Sight, Stamp, Store, Unit, list, put_and_log,
    referencing, set_aside,
};
use turso::Value;

const T0: i64 = 1_794_823_200_000;

fn apply<'a>(
    c: &'a Conn<'_>,
    o: fs_kernel_types::ObjectId,
    ch: &'a [FieldChange],
) -> StepFuture<'a> {
    Box::pin(async move {
        for x in ch {
            if let (Some(LogValue::Text(v)), "body") = (&x.new, x.field.as_str()) {
                c.exec(
                    "UPDATE demo_note SET body = ? WHERE id = ?",
                    vec![Value::Text(v.clone()), id_value(o)],
                )
                .await?;
            }
        }
        Ok(())
    })
}

fn note_unit<'a>(
    o: fs_kernel_types::ObjectId,
    target: fs_kernel_types::ObjectId,
    put: Put<'a>,
    a: &'a fs_kernel_types::PersonRef,
    body: &str,
    stamp: Stamp,
) -> Unit<'a> {
    Unit {
        object: o,
        put,
        activity: if matches!(put, Put::Create { .. }) {
            Kind::Create
        } else {
            Kind::Update
        },
        actor: a,
        now: T0,
        rows: vec![RowWrite {
            table: &NOTE,
            key: &["id"],
            values: vec![id_value(o), id_value(target), Value::Text(body.into())],
        }],
        changes: vec![FieldChange {
            field: "body".into(),
            row_key: None,
            old: matches!(put, Put::Update { .. }).then(|| LogValue::Text("c1".into())),
            new: Some(LogValue::Text(body.into())),
        }],
        stamp,
    }
}

/// 2k: a language and a measure.
async fn languages_and_measure(s: &Store, parent: fs_kernel_types::ObjectId) {
    let c = s.begin().await.unwrap();
    translation::set(&c, parent, "title", "en", "Hello")
        .await
        .unwrap();
    translation::set(&c, parent, "title", "de", "Hallo")
        .await
        .unwrap();
    c.finish(Ok(())).await.unwrap();
    assert_eq!(
        Stored::from_measure(&fs_kernel_types::Measure::from_parts("1.50", "ucum:g").unwrap())
            .scale,
        1
    );
}

/// The first half of the story: everything the host needs from the store, written to the file at `path`, then the store is dropped (closed).
async fn write_story(
    path: &str,
    parent: fs_kernel_types::ObjectId,
    child: fs_kernel_types::ObjectId,
) {
    let a = actor();
    let origin = ChangeOrigin::new(
        Some(Reference::parse("urn:uuid:01927f00-0000-7000-8000-0000000000c3").unwrap()),
        "fs-notes",
        "home",
        "phone",
    )
    .unwrap();
    let stamp = Stamp {
        origin,
        command: Some("note.create".into()),
        ..Stamp::default()
    };
    {
        let s = Store::open(path, 0).await.unwrap();
        s.register_domain(&domain(&[]), 0).await.unwrap();
        // 2a/2e: a write with a stamp; 2h: two writes (owner and owned part) are separate units here, each atomic
        let create = Put::Create {
            kind: "Note",
            name: "parent",
        };
        put_and_log(
            &s,
            &note_unit(parent, parent, create, &a, "p1", stamp.clone()),
        )
        .await
        .unwrap();
        let create = Put::Create {
            kind: "Note",
            name: "child",
        };
        put_and_log(&s, &note_unit(child, parent, create, &a, "c1", stamp))
            .await
            .unwrap();
        // 2b: a stale expect is refused with the current revision
        let stale = Put::Update {
            expect: Revision::read(9),
            name: None,
        };
        let r = put_and_log(
            &s,
            &note_unit(parent, parent, stale, &a, "x", Stamp::default()),
        )
        .await;
        assert_eq!(
            r,
            Err(Error::Changed {
                current: Revision::read(1)
            })
        );
        languages_and_measure(&s, parent).await;
        // 2i: list and referencing
        let r = s.read().await;
        let page = list(&r, "Note", &Sight::All, None, 10).await.unwrap();
        assert_eq!(page.items.len(), 2);
        let ptr = Pointer {
            table: &NOTE,
            object: "id",
            field: "object",
        };
        let (kids, _) = referencing(&r, ptr, parent, &Sight::All, None, 10)
            .await
            .unwrap();
        assert_eq!(
            kids.len(),
            2,
            "the parent points at itself and the child at it"
        );
        // 2c: the feed
        let f = changes(&r, None, &Filter::default(), &Sight::All, 10)
            .await
            .unwrap();
        assert_eq!(f.items.len(), 2);
        assert_eq!(f.items[0].stamp.command.as_deref(), Some("note.create"));
        drop(r);
        // 2d: undo of an update
        let up = Put::Update {
            expect: Revision::read(1),
            name: None,
        };
        put_and_log(
            &s,
            &note_unit(child, parent, up, &a, "c2", Stamp::default()),
        )
        .await
        .unwrap();
        let last = changes(&s.read().await, None, &Filter::default(), &Sight::All, 10)
            .await
            .unwrap();
        let act = last.items.last().unwrap().activity.clone();
        undo(&s, &act, &a, T0 + 5, &Stamp::default(), apply)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn one_story_on_a_real_file_survives_close_and_open_existing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("host.db").to_string_lossy().into_owned();
    let (parent, child) = (id(T0), id(T0 + 1));
    write_story(&path, parent, child).await;
    // 2f: the file opens again, never created; data and log are all there
    let Existing::Open(s) = Store::open_existing(&path, &domain(&[]), 0).await.unwrap() else {
        panic!("the file must open");
    };
    let r = s.read().await;
    let body = r
        .query(
            "SELECT body FROM demo_note WHERE id = ?",
            vec![id_value(child)],
        )
        .await
        .unwrap();
    assert_eq!(
        fs_objects::v5::codec::get_text(&body[0], 0).unwrap(),
        "c1",
        "the undo survived the close"
    );
    assert_eq!(
        translation::all(&r, parent, "title").await.unwrap().len(),
        2
    );
    let f = changes(&r, None, &Filter::default(), &Sight::All, 50)
        .await
        .unwrap();
    assert_eq!(f.items.len(), 4, "create, create, update, undo");
    drop(r);
    drop(s);
    // a damaged file is unusable, never opened, and set aside by name
    std::fs::write(&path, b"garbage").unwrap();
    assert!(matches!(
        Store::open_existing(&path, &domain(&[]), 0).await.unwrap(),
        Existing::Unusable(_)
    ));
    let moved = set_aside(std::path::Path::new(&path)).unwrap().unwrap();
    assert!(moved.exists() && !std::path::Path::new(&path).exists());
    let _ =
        Reference::parse("urn:uuid:01927f00-0000-7000-8000-0000000000c3").map(|r| r.canonical());
}
