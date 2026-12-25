//! The number of a row in its owner's log (`owner_seq`, schema 8): gap-free per owner, taken from a high-water counter that is never
//! lowered, never shown to a reader, and given only to rows that have an owner.

use fs_object::ObjectId;
use fs_objects::testing::{options, owner};
use fs_objects::*;
use serde_json::json;

mod common;
use common::*;

/// Raw read of the numbers of every row of a file, ascending by id: `(owner_id, owner_seq)`.
async fn numbers(path: &std::path::Path) -> Vec<(String, Option<i64>)> {
    let db = turso::Builder::new_local(path.to_str().unwrap())
        .build()
        .await
        .unwrap();
    let c = db.connect().unwrap();
    let mut rows = c
        .query("SELECT owner_id, owner_seq FROM activities ORDER BY id", ())
        .await
        .unwrap();
    let mut out = Vec::new();
    while let Some(r) = rows.next().await.unwrap() {
        let id = match r.get_value(0).unwrap() {
            turso::Value::Text(t) => t,
            other => panic!("{other:?}"),
        };
        let seq = match r.get_value(1).unwrap() {
            turso::Value::Integer(n) => Some(n),
            _ => None,
        };
        out.push((id, seq));
    }
    out
}

async fn high(path: &std::path::Path) -> Option<i64> {
    let db = turso::Builder::new_local(path.to_str().unwrap())
        .build()
        .await
        .unwrap();
    let c = db.connect().unwrap();
    let mut rows = c
        .query("SELECT high FROM activity_counters", ())
        .await
        .unwrap();
    match rows.next().await.unwrap() {
        Some(r) => match r.get_value(0).unwrap() {
            turso::Value::Integer(n) => Some(n),
            _ => None,
        },
        None => None,
    }
}

/// (1) Numbers rise by one in write order, from 1.
#[tokio::test]
async fn numbers_rise_by_one_from_one() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.db");
    {
        let s = TursoStore::open_with(&path, options()).await.unwrap();
        let o = obj("Note", "a");
        let id = o.envelope.id;
        s.put(o, ME).await.unwrap();
        s.log(ActivityKind::Read, id, ME, json!({})).await.unwrap();
        s.log(ActivityKind::Read, id, ME, json!({})).await.unwrap();
    }
    let seqs: Vec<_> = numbers(&path).await.into_iter().map(|(_, s)| s).collect();
    assert_eq!(seqs, vec![Some(1), Some(2), Some(3)]);
    assert_eq!(high(&path).await, Some(3));
}

/// (2) A write that fails takes no number: the next one carries on without a hole.
#[tokio::test]
async fn a_failed_write_takes_no_number() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("b.db");
    {
        let s = TursoStore::open_with(&path, options()).await.unwrap();
        let o = obj("Note", "a");
        let id = o.envelope.id;
        s.put(o, ME).await.unwrap();
        // an update of an object that is not there is refused before anything is written
        let missing = obj("Note", "ghost");
        assert!(
            s.write_by(
                &By::new(ME, owner()),
                vec![Write::Put {
                    object: missing,
                    expect: Some(7),
                }]
            )
            .await
            .map_or(true, |o| !matches!(o, Outcome::Done(_)))
        );
        s.log(ActivityKind::Read, id, ME, json!({})).await.unwrap();
    }
    let seqs: Vec<_> = numbers(&path).await.into_iter().map(|(_, s)| s).collect();
    assert_eq!(
        seqs,
        vec![Some(1), Some(2)],
        "no hole after a refused write"
    );
}

/// (3) The counter is never lowered: after the rows of an object are purged, the next row takes the next number, never an old one.
#[tokio::test]
async fn a_number_is_never_used_twice_after_rows_are_erased() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("c.db");
    {
        let s = TursoStore::open_with(&path, options()).await.unwrap();
        let o = obj("Note", "a");
        let id = o.envelope.id;
        s.put(o, ME).await.unwrap();
        s.log(ActivityKind::Read, id, ME, json!({})).await.unwrap();
        s.purge_object(id).await.unwrap();
        let o2 = obj("Note", "b");
        s.put(o2, ME).await.unwrap();
    }
    let seqs: Vec<_> = numbers(&path).await.into_iter().map(|(_, s)| s).collect();
    assert_eq!(
        seqs,
        vec![Some(3)],
        "the erased numbers 1 and 2 are not used again"
    );
    assert_eq!(high(&path).await, Some(3));
}

/// (4) A store without an owner refuses to log (every activity belongs to a person from schema 8 on).
#[tokio::test]
async fn a_row_without_an_owner_is_refused() {
    let s = TursoStore::open_with(":memory:", OpenOptions::default())
        .await
        .unwrap();
    let id = ObjectId::new();
    assert!(
        s.log(ActivityKind::Read, id, ME, json!({})).await.is_err(),
        "the store has no owner"
    );
}

/// (5) A reader never gets the number: the activity as a reader sees it has no such field.
#[tokio::test]
async fn a_reader_never_sees_the_number() {
    let s = TursoStore::open_with(":memory:", options()).await.unwrap();
    s.put(obj("Note", "a"), ME).await.unwrap();
    let rows = s.activities(&ActivityFilter::default()).await.unwrap();
    assert_eq!(rows.len(), 1);
    let shown = serde_json::to_string(&rows[0]).unwrap();
    assert!(
        !shown.contains("owner_seq") && !shown.contains("seq"),
        "{shown}"
    );
}

/// (6) The migration from schema 7 numbers every old row WITH an owner in its owner's log, ascending by id, each owner from 1,
/// sets the counters, and leaves a row WITHOUT an owner un-numbered.
#[tokio::test]
async fn the_migration_numbers_old_rows_per_owner_and_leaves_ownerless_rows() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("d.db");
    {
        let s = TursoStore::open_with(&path, options()).await.unwrap();
        s.put(obj("Note", "a"), ME).await.unwrap();
        s.put(obj("Note", "b"), ME).await.unwrap();
    }
    {
        let db = turso::Builder::new_local(path.to_str().unwrap())
            .build()
            .await
            .unwrap();
        let c = db.connect().unwrap();
        // make it look like a file of schema 7: no numbers, no counters, plus one row of another owner and one without owner
        c.execute("UPDATE activities SET owner_seq = NULL", ())
            .await
            .unwrap();
        c.execute("DELETE FROM activity_counters", ())
            .await
            .unwrap();
        for (id, owner_id) in [
            (
                "0190a000-0000-7000-8000-000000000001",
                "urn:uuid:aaaaaaaa-0000-7000-8000-000000000001",
            ),
            (
                "0190a000-0000-7000-8000-000000000002",
                "urn:uuid:aaaaaaaa-0000-7000-8000-000000000001",
            ),
            ("0190a000-0000-7000-8000-000000000003", ""),
        ] {
            c.execute(
                "INSERT INTO activities (id, kind, object_id, actor, at, target, payload, synced, owner_id, owner_art) VALUES (?, 'Read', ?, 'x', 1, NULL, '{}', 0, ?, ?)",
                (id, "0190b000-0000-7000-8000-000000000009", owner_id, if owner_id.is_empty() { "" } else { "person" }),
            )
            .await
            .unwrap();
        }
        c.execute("UPDATE schema_version SET version = 7", ())
            .await
            .unwrap();
    }
    let _ = TursoStore::open_with(&path, options()).await.unwrap();
    let rows = numbers(&path).await;
    let by_owner = |who: &str| -> Vec<Option<i64>> {
        rows.iter()
            .filter(|(o, _)| o == who)
            .map(|(_, s)| *s)
            .collect()
    };
    assert_eq!(
        by_owner("urn:uuid:aaaaaaaa-0000-7000-8000-000000000001"),
        vec![Some(1), Some(2)],
        "the second owner starts at 1"
    );
    assert_eq!(
        by_owner(""),
        vec![None],
        "a row without an owner stays un-numbered"
    );
    let mine = rows
        .iter()
        .filter(|(o, s)| !o.is_empty() && !o.ends_with("0001") && s.is_some())
        .count();
    assert_eq!(mine, 2, "the store owner's two rows are numbered");
}
