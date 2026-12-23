//! OV5-2 and OV5-3 of the S-8 batch: the stamp of an activity (origin parts, command, run, step) and the revision after the write.
//! Pattern: Conformance kit (typed columns, untold = NULL never an empty text, an old row reads as untold, the revision rises with the object).
#![cfg(feature = "v5")]

mod common_v5;

use common_v5::{NOTE, actor, id, store};
use fs_kernel_types::{BasicValue, ChangeOrigin, Reference, Revision};
use fs_objects::v5::codec::{get_text, id_value};
use fs_objects::v5::log::Kind;
use fs_objects::v5::{Error, Put, RowWrite, Stamp, Store, Unit, put_and_log};
use turso::Value;

const T0: i64 = 1_794_823_200_000;

fn unit<'a>(
    o: fs_kernel_types::ObjectId,
    put: Put<'a>,
    a: &'a fs_kernel_types::PersonRef,
    stamp: Stamp,
) -> Unit<'a> {
    Unit {
        object: o,
        put,
        activity: Kind::Create,
        actor: a,
        now: T0,
        rows: vec![RowWrite {
            table: &NOTE,
            key: &["id"],
            values: vec![id_value(o), id_value(o), Value::Text("b".into())],
        }],
        changes: vec![],
        stamp,
    }
}

async fn activities(s: &Store, o: fs_kernel_types::ObjectId) -> Vec<String> {
    let rows = s
        .read()
        .await
        .query(
            "SELECT id FROM activity WHERE object = ? ORDER BY id",
            vec![id_value(o)],
        )
        .await
        .unwrap();
    rows.iter().map(|r| get_text(r, 0).unwrap()).collect()
}

fn full() -> Stamp {
    let person = Reference::parse("urn:uuid:01927f00-0000-7000-8000-0000000000c3").unwrap();
    Stamp {
        origin: ChangeOrigin::new(Some(person), "fs-notes", "home", "phone").unwrap(),
        command: Some("note.create".into()),
        context: Some("run-1".into()),
        step: Some("step-1".into()),
        revision: None,
    }
}

#[tokio::test]
async fn every_part_of_the_stamp_is_written_and_read_back_and_the_revision_is_filled_in() {
    let s = store(&[]).await;
    let (o, a) = (id(T0), actor());
    let put = Put::Create {
        kind: "Note",
        name: "n",
    };
    put_and_log(&s, &unit(o, put, &a, full())).await.unwrap();
    let act = activities(&s, o).await;
    let got = Stamp::of(&s.read().await, &act[0]).await.unwrap();
    assert_eq!(got.origin, full().origin);
    assert_eq!(got.command.as_deref(), Some("note.create"));
    assert_eq!(got.context.as_deref(), Some("run-1"));
    assert_eq!(got.step.as_deref(), Some("step-1"));
    assert_eq!(got.revision, Some(Revision::read(1)));
}

#[tokio::test]
async fn the_revision_of_each_activity_rises_with_the_object() {
    let s = store(&[]).await;
    let (o, a) = (id(T0), actor());
    let create = Put::Create {
        kind: "Note",
        name: "n",
    };
    put_and_log(&s, &unit(o, create, &a, Stamp::default()))
        .await
        .unwrap();
    for n in 1..=2 {
        let up = Put::Update {
            expect: Revision::read(n),
            name: None,
        };
        put_and_log(&s, &unit(o, up, &a, Stamp::default()))
            .await
            .unwrap();
    }
    let acts = activities(&s, o).await;
    let c = s.read().await;
    let mut revs = Vec::new();
    for act in acts {
        revs.push(Stamp::of(&c, &act).await.unwrap().revision);
    }
    let want: Vec<_> = (1..=3).map(|n| Some(Revision::read(n))).collect();
    assert_eq!(revs, want);
}

#[tokio::test]
async fn a_part_nobody_said_is_null_never_an_empty_text() {
    let s = store(&[]).await;
    let (o, a) = (id(T0), actor());
    let put = Put::Create {
        kind: "Note",
        name: "n",
    };
    put_and_log(&s, &unit(o, put, &a, Stamp::default()))
        .await
        .unwrap();
    let rows = s
        .read()
        .await
        .query(
            "SELECT origin_person, origin_program, origin_instance, origin_device, command_key, context, step FROM activity",
            Vec::new(),
        )
        .await
        .unwrap();
    assert!(rows[0].iter().all(|v| matches!(v, Value::Null)), "{rows:?}");
    let act = activities(&s, o).await;
    let got = Stamp::of(&s.read().await, &act[0]).await.unwrap();
    assert!(got.origin.is_untold());
}

#[tokio::test]
async fn a_bad_part_is_refused_and_nothing_of_the_unit_is_written() {
    let s = store(&[]).await;
    let (o, a) = (id(T0), actor());
    for bad in ["", "two\nlines", &"x".repeat(201)] {
        let stamp = Stamp {
            command: Some(bad.to_owned()),
            ..Stamp::default()
        };
        let put = Put::Create {
            kind: "Note",
            name: "n",
        };
        let r = put_and_log(&s, &unit(o, put, &a, stamp)).await;
        assert!(matches!(r, Err(Error::Invalid(_))), "{bad:?}: {r:?}");
    }
    assert_eq!(activities(&s, o).await.len(), 0);
    let none = s
        .read()
        .await
        .query("SELECT 1 FROM objects", Vec::new())
        .await
        .unwrap();
    assert_eq!(none.len(), 0, "the envelope was rolled back too");
    let _ = full().origin.person().map(BasicValue::canonical);
}

#[tokio::test]
async fn an_old_row_reads_as_untold() {
    let s = store(&[]).await;
    let (o, a) = (id(T0), actor());
    let put = Put::Create {
        kind: "Note",
        name: "n",
    };
    put_and_log(&s, &unit(o, put, &a, full())).await.unwrap();
    let act = activities(&s, o).await.remove(0);
    let c = s.begin().await.unwrap();
    c.run("UPDATE activity SET origin_person = NULL, origin_program = NULL, origin_instance = NULL, origin_device = NULL, command_key = NULL, context = NULL, step = NULL, rev = NULL")
        .await
        .unwrap();
    c.finish(Ok(())).await.unwrap();
    assert_eq!(
        Stamp::of(&s.read().await, &act).await.unwrap(),
        Stamp::default()
    );
}
