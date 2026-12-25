//! A version 3 file as fs-objects at commit 60df691 wrote it (unlogged marks, no purge tables, no `redacted`
//! column) opens, migrates to 4 in place, and purge, identity and the unlogged guard work on it.

use fs_objects::traits::{StoreInfo, UnloggedObjects};
use fs_objects::*;

mod common;
use common::*;

#[tokio::test]
async fn a_real_version_3_file_migrates_and_everything_new_works() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v3.db");
    {
        let db = turso::Builder::new_local(path.to_str().unwrap())
            .build()
            .await
            .unwrap();
        let c = db.connect().unwrap();
        c.execute_batch(V3_SCHEMA).await.unwrap();
        c.execute_batch(&old_rows_sql()).await.unwrap();
    }
    let s = TursoStore::open_with(&path, fs_objects::testing::options())
        .await
        .unwrap();
    assert_eq!(s.schema_version(), 8);
    assert_old_rows_survive(&s).await;
    let a = note("a", "text");
    s.put(a.clone(), ME).await.unwrap(); // the first logged put used to fail here
    let ballot = obj("Box", "b");
    s.put_unlogged(ballot.clone()).await.unwrap();
    assert!(s.get(ballot.envelope.id).await.is_err());
    s.purge_object(a.envelope.id).await.unwrap();
    s.put(a.clone(), ME).await.unwrap();
    let id = StoreInfo::identity(&s);
    drop(s);
    let s = TursoStore::open_with(&path, fs_objects::testing::options())
        .await
        .unwrap();
    assert_eq!(StoreInfo::identity(&s), id);
    assert!(s.get(a.envelope.id).await.unwrap().is_some());
}
