//! The mark "this object was ever shared" (schema 9): set by the store in the transaction of the write that widens who can see the
//! object, never cleared, and true for every object that existed when the mark was introduced.

use fs_object::ObjectId;
use fs_objects::testing::options;
use fs_objects::*;

mod common;
use common::*;

fn addressed(name: &str) -> StoredObject {
    let mut o = obj("Note", name);
    o.envelope.to = vec!["https://example.org/users/friend".into()];
    o
}

/// (1) An object nobody was ever told about is not shared.
#[tokio::test]
async fn an_unaddressed_object_is_not_shared() {
    let s = TursoStore::open_with(":memory:", options()).await.unwrap();
    let o = obj("Note", "mine");
    let id = o.envelope.id;
    s.put(o, ME).await.unwrap();
    assert!(!s.shared_ever(id).await.unwrap());
}

/// (2) Writer 1: a write that addresses the object to somebody marks it; a later write that takes the address away does not clear it.
#[tokio::test]
async fn addressing_marks_the_object_and_nothing_clears_it() {
    let s = TursoStore::open_with(":memory:", options()).await.unwrap();
    let mut o = addressed("shared");
    let id = o.envelope.id;
    s.put(o.clone(), ME).await.unwrap();
    assert!(s.shared_ever(id).await.unwrap());
    o.envelope.to.clear();
    let stored = s.get(id).await.unwrap().unwrap();
    o.rev = stored.rev;
    s.put(o, ME).await.unwrap();
    assert!(
        s.shared_ever(id).await.unwrap(),
        "taking the address away does not take the mark away"
    );
}

/// (3) Writer 2: handing the activities of an object to the hub (a sync export) marks the object; objects not in that range stay clear.
#[tokio::test]
async fn a_sync_export_marks_the_objects_it_covers() {
    let s = TursoStore::open_with(":memory:", options()).await.unwrap();
    let first = obj("Note", "first");
    let first_id = first.envelope.id;
    s.put(first, ME).await.unwrap();
    let up_to = s
        .activities(&ActivityFilter::default())
        .await
        .unwrap()
        .last()
        .unwrap()
        .id;
    let second = obj("Note", "second");
    let second_id = second.envelope.id;
    s.put(second, ME).await.unwrap();
    s.mark_synced(up_to).await.unwrap();
    assert!(s.shared_ever(first_id).await.unwrap());
    assert!(
        !s.shared_ever(second_id).await.unwrap(),
        "an object after the exported range is not marked"
    );
}

/// (4) An object the store never heard of reads as shared: the safe answer, nothing is erased on it.
#[tokio::test]
async fn an_unknown_object_reads_as_shared() {
    let s = TursoStore::open_with(":memory:", options()).await.unwrap();
    assert!(s.shared_ever(ObjectId::new()).await.unwrap());
}

/// (5) The migration from schema 8: every object that exists counts as shared (the history is unknown).
#[tokio::test]
async fn the_migration_counts_every_existing_object_as_shared() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("e.db");
    let id = {
        let s = TursoStore::open_with(&path, options()).await.unwrap();
        let o = obj("Note", "old");
        let id = o.envelope.id;
        s.put(o, ME).await.unwrap();
        id
    };
    {
        let db = turso::Builder::new_local(path.to_str().unwrap())
            .build()
            .await
            .unwrap();
        let c = db.connect().unwrap();
        c.execute("DROP TABLE shared_objects", ()).await.unwrap();
        c.execute("UPDATE schema_version SET version = 8", ())
            .await
            .unwrap();
    }
    let s = TursoStore::open_with(&path, options()).await.unwrap();
    assert_eq!(s.schema_version(), 9);
    assert!(
        s.shared_ever(id).await.unwrap(),
        "unknown history counts as shared"
    );
}

/// (6) The tree row: the mark is written in exactly two places (the sealed function and the migration), never anywhere else.
#[test]
fn only_the_sealed_writer_and_the_migration_insert_the_mark() {
    fn scan(dir: &std::path::Path, hits: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                scan(&p, hits);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&p).unwrap();
                if text.contains("INTO shared_objects") {
                    hits.push(p.file_name().unwrap().to_string_lossy().into_owned());
                }
            }
        }
    }
    let mut hits = Vec::new();
    scan(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut hits,
    );
    hits.sort();
    assert_eq!(hits, vec!["migration_v8.rs", "shared.rs"]);
    // nothing deletes a mark either
    let mut deletes = Vec::new();
    for name in ["shared.rs", "migration_v8.rs"] {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/turso")
            .join(name);
        if std::fs::read_to_string(p)
            .unwrap()
            .contains("DELETE FROM shared_objects")
        {
            deletes.push(name);
        }
    }
    assert_eq!(deletes, Vec::<&str>::new());
}
