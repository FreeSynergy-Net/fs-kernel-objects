//! `v5::DiskFiles` hardening (audit card CP-1 follow-up): a most size on read and write, a real `remove`, and the sweep of `.part-` leftovers.
//! Pattern: Conformance kit (one row per promise). The owner-only Windows folder (ACL) is not here: it needs the Windows API (card stays open).
#![cfg(feature = "v5")]

use std::fs;
use std::time::Duration;

use fs_kernel_types::MediaType;
use fs_objects::v5::DiskFiles;
use fs_objects::v5::files::FileStore;

fn media() -> MediaType {
    MediaType("text/plain".into())
}

fn fresh(limit: u64) -> (tempfile::TempDir, std::path::PathBuf, DiskFiles) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("files");
    let files = DiskFiles::open(&root).unwrap().with_limit(limit);
    (tmp, root, files)
}

#[tokio::test]
async fn a_file_above_the_most_size_is_refused_on_write_and_nothing_is_left() {
    let (_tmp, root, files) = fresh(8);
    assert!(files.write(vec![1; 9], &media()).await.is_err());
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    let ok = files.write(vec![1; 8], &media()).await.unwrap();
    assert_eq!(files.read(&ok).await.unwrap().len(), 8);
}

#[tokio::test]
async fn a_file_that_grew_past_the_most_size_is_refused_on_read() {
    let (_tmp, root, files) = fresh(1000);
    let r = files.write(vec![7; 100], &media()).await.unwrap();
    let small = DiskFiles::open(&root).unwrap().with_limit(50);
    assert!(
        small.read(&r).await.is_err(),
        "100 bytes above a limit of 50"
    );
    assert_eq!(files.read(&r).await.unwrap().len(), 100);
}

#[tokio::test]
async fn remove_takes_the_file_away_and_a_missing_name_is_no_error() {
    let (_tmp, root, files) = fresh(1000);
    let r = files.write(b"gone soon".to_vec(), &media()).await.unwrap();
    assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    files.remove(&r).await.unwrap();
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    assert!(files.read(&r).await.is_err());
    files.remove(&r).await.unwrap();
}

#[tokio::test]
async fn the_sweep_removes_old_part_files_only() {
    let (_tmp, root, files) = fresh(1000);
    let kept = files.write(b"kept".to_vec(), &media()).await.unwrap();
    fs::write(root.join(".part-old"), b"cut off").unwrap();
    fs::write(root.join("other.txt"), b"not ours").unwrap();
    assert_eq!(
        files.clean_parts(Duration::from_secs(3600)).await.unwrap(),
        0,
        "too young"
    );
    assert_eq!(files.clean_parts(Duration::ZERO).await.unwrap(), 1);
    assert!(!root.join(".part-old").exists());
    assert!(root.join("other.txt").exists(), "only .part- files go");
    assert_eq!(files.read(&kept).await.unwrap(), b"kept");
}
