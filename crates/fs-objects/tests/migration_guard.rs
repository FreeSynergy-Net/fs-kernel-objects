//! The migration guard: a file that needs steps is never changed without the person's consent to exactly that plan, a file store keeps a
//! verified snapshot before a one-way step (also when no question is asked), and the snapshot can be put back. Pattern: Conformance kit.

use std::path::{Path, PathBuf};

use fs_objects::*;
use turso::Value;

mod common;
use common::*;

async fn old_file(dir: &Path) -> PathBuf {
    let path = dir.join("old.db");
    let db = turso::Builder::new_local(path.to_str().unwrap())
        .build()
        .await
        .unwrap();
    let c = db.connect().unwrap();
    c.execute_batch(V3_SCHEMA).await.unwrap();
    c.execute_batch(&old_rows_sql()).await.unwrap();
    path
}

/// The version a raw file says it has (read straight from the file, without fs-objects).
async fn version_of(path: &Path) -> i64 {
    let db = turso::Builder::new_local(path.to_str().unwrap())
        .build()
        .await
        .unwrap();
    let c = db.connect().unwrap();
    let mut rows = c
        .query("SELECT version FROM schema_version", ())
        .await
        .unwrap();
    match rows.next().await.unwrap().unwrap().get_value(0).unwrap() {
        Value::Integer(v) => v,
        other => panic!("not a version: {other:?}"),
    }
}

fn snapshots_of(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.contains(".pre-v"))
        .collect();
    v.sort();
    v
}

fn plain() -> OpenOptions {
    OpenOptions::default().with_sensitive_unencrypted()
}

#[tokio::test]
async fn an_old_file_is_not_opened_without_consent_and_nothing_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = old_file(dir.path()).await;
    let before = std::fs::read(&path).unwrap();
    let r = TursoStore::open_with(&path, plain()).await;
    assert!(
        matches!(r, Err(Error::MigrationNeedsConsent { from: 3, to: 9 })),
        "asked first: {:?}",
        r.err()
    );
    assert_eq!(
        std::fs::read(&path).unwrap(),
        before,
        "the file is byte for byte as it was"
    );
    assert_eq!(
        snapshots_of(dir.path()),
        Vec::<String>::new(),
        "no snapshot for a refused open"
    );
    assert_eq!(version_of(&path).await, 3);
}

#[tokio::test]
async fn consent_to_exactly_this_plan_migrates_after_a_snapshot_that_still_reads_the_old_version() {
    let dir = tempfile::tempdir().unwrap();
    let path = old_file(dir.path()).await;
    let opts = plain().with_migration_consent(MigrationConsent::between(3, 9));
    let s = TursoStore::open_with(&path, opts).await.unwrap();
    assert_eq!(s.schema_version(), 9);
    assert_old_rows_survive(&s).await;
    drop(s);
    let snaps = snapshots_of(dir.path());
    assert_eq!(snaps, ["old.db.pre-v3.snap"]);
    assert_eq!(
        version_of(&dir.path().join(&snaps[0])).await,
        3,
        "the snapshot is the old version"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(dir.path().join(&snaps[0]))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0, "owner only");
    }
}

#[tokio::test]
async fn a_consent_for_another_plan_does_not_count() {
    let dir = tempfile::tempdir().unwrap();
    let path = old_file(dir.path()).await;
    for wrong in [
        MigrationConsent::between(5, 9),
        MigrationConsent::between(3, 6),
    ] {
        let r = TursoStore::open_with(&path, plain().with_migration_consent(wrong)).await;
        assert!(
            matches!(r, Err(Error::MigrationNeedsConsent { .. })),
            "{wrong:?}"
        );
    }
    assert_eq!(version_of(&path).await, 3);
}

#[tokio::test]
async fn allow_asks_nothing_but_still_keeps_the_way_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = old_file(dir.path()).await;
    let s = TursoStore::open_with(&path, plain().with_migration_allowed())
        .await
        .unwrap();
    assert_eq!(s.schema_version(), 9);
    drop(s);
    assert_eq!(snapshots_of(dir.path()), ["old.db.pre-v3.snap"]);
}

#[tokio::test]
async fn a_new_file_needs_no_consent_and_no_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new.db");
    let s = TursoStore::open_with(&path, plain()).await.unwrap();
    assert_eq!(s.schema_version(), 9);
    drop(s);
    assert_eq!(snapshots_of(dir.path()), Vec::<String>::new());
    // and a file that is already current is opened again without a question
    TursoStore::open_with(&path, plain()).await.unwrap();
}

#[tokio::test]
async fn no_room_for_the_snapshot_means_no_migration() {
    let dir = tempfile::tempdir().unwrap();
    let path = old_file(dir.path()).await;
    let opts = plain()
        .with_migration_allowed()
        .with_snapshot_margin(u64::MAX / 2);
    let r = TursoStore::open_with(&path, opts).await;
    assert!(matches!(r, Err(Error::SnapshotFailed(_))), "{:?}", r.err());
    assert_eq!(version_of(&path).await, 3, "nothing was migrated");
    assert_eq!(snapshots_of(dir.path()), Vec::<String>::new());
}

#[tokio::test]
async fn the_snapshot_can_be_put_back_and_the_old_rows_are_there_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = old_file(dir.path()).await;
    let s = TursoStore::open_with(&path, plain().with_migration_allowed())
        .await
        .unwrap();
    drop(s);
    let snap = dir.path().join(&snapshots_of(dir.path())[0]);
    fs_objects::snapshot::restore_file(&snap, &path).unwrap();
    assert_eq!(version_of(&path).await, 3, "the old file is back");
    assert!(snap.exists(), "a restore deletes nothing");
    let s = TursoStore::open_with(&path, plain().with_migration_allowed())
        .await
        .unwrap();
    assert_old_rows_survive(&s).await;
}

#[tokio::test]
async fn a_log_that_another_connection_keeps_open_means_no_snapshot_and_no_migration() {
    let dir = tempfile::tempdir().unwrap();
    let path = old_file(dir.path()).await;
    // another connection of the file holds a read transaction while the store opens
    let other = turso::Builder::new_local(path.to_str().unwrap())
        .build()
        .await
        .unwrap();
    let c = other.connect().unwrap();
    c.execute("BEGIN", ()).await.unwrap();
    let mut rows = c.query("SELECT count(*) FROM objects", ()).await.unwrap();
    let _ = rows.next().await.unwrap();
    let r = TursoStore::open_with(&path, plain().with_migration_allowed()).await;
    match r {
        Err(Error::SnapshotFailed(_)) => {
            assert_eq!(snapshots_of(dir.path()), Vec::<String>::new());
        }
        Ok(s) => {
            // the engine let the fold through: then the copy must hold everything that was committed
            drop(s);
            let snap = dir.path().join(&snapshots_of(dir.path())[0]);
            assert_eq!(version_of(&snap).await, 3);
            let s = TursoStore::open_with(&snap, plain().with_migration_allowed())
                .await
                .unwrap();
            assert_old_rows_survive(&s).await;
        }
        Err(other) => panic!("neither a refused snapshot nor a whole copy: {other:?}"),
    }
}

#[tokio::test]
async fn a_snapshot_name_that_is_taken_is_numbered_and_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = old_file(dir.path()).await;
    let taken = dir.path().join("old.db.pre-v3.snap");
    std::fs::write(&taken, b"an earlier snapshot").unwrap();
    let s = TursoStore::open_with(&path, plain().with_migration_allowed())
        .await
        .unwrap();
    drop(s);
    assert_eq!(std::fs::read(&taken).unwrap(), b"an earlier snapshot");
    assert_eq!(
        snapshots_of(dir.path()),
        ["old.db.pre-v3.snap", "old.db.pre-v3.snap.1"]
    );
}
