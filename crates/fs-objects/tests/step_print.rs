//! The step key acts once, but only for the same request of the same actor (`By::step_for`, `Outcome::StepReused`).

use fs_kernel_objects::testing::{options, owner};
use fs_kernel_objects::*;
use serde_json::json;

mod common;
use common::*;

const OTHER: &str = "https://example.org/users/other";

fn by(actor: &str, request: &[u8]) -> By {
    By::new(actor, owner()).step_for("run", "s1", request)
}

fn put(o: StoredObject) -> Write {
    Write::Put {
        object: o,
        expect: None,
    }
}

fn done(o: Outcome) -> Recorded {
    match o {
        Outcome::Done(r) => r,
        other => panic!("expected Done, got {other:?}"),
    }
}

async fn owned() -> TursoStore {
    TursoStore::open_with(":memory:", options()).await.unwrap()
}

async fn log_len(s: &TursoStore) -> usize {
    s.activities(&ActivityFilter::default())
        .await
        .unwrap()
        .len()
}

/// (1) Same key, same fingerprint: the old unit comes back, the log is unchanged.
#[tokio::test]
async fn same_request_is_a_repetition() {
    let s = owned().await;
    let first = done(
        s.write_by(&by(ME, b"a"), vec![put(obj("Note", "a"))])
            .await
            .unwrap(),
    );
    let again = done(
        s.write_by(&by(ME, b"a"), vec![put(obj("Note", "b"))])
            .await
            .unwrap(),
    );
    assert!(again.replayed && !first.replayed);
    assert_eq!(again.head.id, first.head.id);
    assert_eq!(log_len(&s).await, 1);
}

/// (2) Same key, another fingerprint: `StepReused` with the old head, nothing written.
#[tokio::test]
async fn another_request_is_refused() {
    let s = owned().await;
    let first = done(
        s.write_by(&by(ME, b"a"), vec![put(obj("Note", "a"))])
            .await
            .unwrap(),
    );
    let second = obj("Note", "b");
    let id = second.envelope.id;
    match s
        .write_by(&by(ME, b"other"), vec![put(second)])
        .await
        .unwrap()
    {
        Outcome::StepReused { by } => assert_eq!(by.id, first.head.id),
        other => panic!("expected StepReused, got {other:?}"),
    }
    assert_eq!(log_len(&s).await, 1);
    assert!(s.get(id).await.unwrap().is_none());
}

/// (3) A schema 5 file (no `step_print`, a step row) opens as 6; `step_for` on that step is a repetition.
#[tokio::test]
async fn schema_5_file_gets_the_column_and_repeats() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v5.db");
    let first = {
        let s = TursoStore::open_with(&path, options()).await.unwrap();
        #[allow(deprecated)]
        let old = By::new(ME, owner()).step("run", "s1");
        done(s.write_by(&old, vec![put(obj("Note", "a"))]).await.unwrap())
    };
    {
        let db = turso::Builder::new_local(path.to_str().unwrap())
            .build()
            .await
            .unwrap();
        let c = db.connect().unwrap();
        c.execute("ALTER TABLE activities DROP COLUMN step_print", ())
            .await
            .unwrap();
        c.execute("UPDATE schema_version SET version = 5", ())
            .await
            .unwrap();
    }
    let s = TursoStore::open_with(&path, options()).await.unwrap();
    assert_eq!(s.schema_version(), 6);
    let again = done(
        s.write_by(&by(ME, b"x"), vec![put(obj("Note", "b"))])
            .await
            .unwrap(),
    );
    assert!(again.replayed);
    assert_eq!(again.head.id, first.head.id);
    assert_eq!(log_len(&s).await, 1);
}

/// (4) The key belongs to its actor: another actor with the same fingerprint gets `StepReused`.
#[tokio::test]
async fn another_actor_is_refused() {
    let s = owned().await;
    done(
        s.write_by(&by(ME, b"a"), vec![put(obj("Note", "a"))])
            .await
            .unwrap(),
    );
    let r = s
        .write_by(&by(OTHER, b"a"), vec![put(obj("Note", "b"))])
        .await
        .unwrap();
    assert!(matches!(r, Outcome::StepReused { .. }), "{r:?}");
    assert_eq!(log_len(&s).await, 1);
}

/// (5) `revert_by` with the step of a `write_by` is `StepReused`; the revert sets its own fingerprint.
#[tokio::test]
async fn revert_with_the_step_of_a_write_is_refused() {
    let store = owned().await;
    let mut note = obj("Note", "a");
    note.content = json!({"n": 1});
    let unit = done(
        store
            .write_by(&by(ME, b"a"), vec![put(note)])
            .await
            .unwrap(),
    );
    let refused = store.revert_by(unit.head.id, &by(ME, b"a")).await.unwrap();
    assert!(matches!(refused, Outcome::StepReused { .. }), "{refused:?}");
    assert_eq!(log_len(&store).await, 1);
    // the same revert twice is a repetition
    let undo = By::new(ME, owner()).step_for("run", "undo", b"ignored");
    let first = done(store.revert_by(unit.head.id, &undo).await.unwrap());
    let second = done(store.revert_by(unit.head.id, &undo).await.unwrap());
    assert!(second.replayed && first.head.id == second.head.id);
}
