//! `v5::DiskFiles`: the file port on a folder of the local disk.
//!
//! Mutants these tests are aimed at (each made red by the test named): checksum compare on read gone
//! (contract; `a_damaged_file_is_refused_and_written_again`); `named_by` accepting other names
//! (`only_a_checksum_names_a_file`); the "is it there already" check of a write gone or always true
//! (`the_same_bytes_are_one_file`, `a_damaged_file_...`); `O_NOFOLLOW` gone (`a_link_at_a_file_is_not_followed`);
//! the plain-file check gone (`a_pipe_at_a_file_is_refused_without_waiting`); the link check or the trailing-slash
//! handling of `open` gone (`a_link_is_not_a_folder`); the folder mode not set (`folder_and_files_are_private`);
//! `NotFound` mapped like any error, or a path in a refusal (`refusals_name_no_path`, contract).
//! Not testable here (stay alive): the two `sync` calls (power cut), the branch for a refused rename with the bytes
//! already there (Windows with an open file).
#![cfg(feature = "v5")]

mod common_files;

use std::fs;
use std::path::Path;
use std::sync::Arc;

use common_files::file_store_conforms;
use fs_kernel_objects::v5::files::FileStore;
use fs_kernel_objects::v5::original::sha256_hex;
use fs_kernel_objects::v5::{DiskFiles, Error};
use fs_kernel_types::{BasicValue, FileRef, MediaType, Reference};

fn media() -> MediaType {
    MediaType("text/plain".into())
}

fn names(dir: &Path) -> Vec<String> {
    let mut all: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    all.sort();
    all
}

fn fresh() -> (tempfile::TempDir, std::path::PathBuf, DiskFiles) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("a/b/files");
    let files = DiskFiles::open(&root).unwrap();
    (tmp, root, files)
}

#[tokio::test]
async fn the_disk_file_store_keeps_the_contract() {
    let (_tmp, _root, files) = fresh();
    file_store_conforms(&files).await;
}

#[tokio::test]
async fn a_file_is_there_after_opening_again() {
    let (_tmp, root, files) = fresh();
    let r = files.write(b"kept".to_vec(), &media()).await.unwrap();
    drop(files);
    let again = DiskFiles::open(&root).unwrap();
    assert_eq!(again.read(&r).await.unwrap(), b"kept");
}

#[tokio::test]
async fn the_same_bytes_are_one_file() {
    let (_tmp, root, files) = fresh();
    let one = files.write(b"same".to_vec(), &media()).await.unwrap();
    #[cfg(unix)]
    let before =
        std::os::unix::fs::MetadataExt::ino(&fs::metadata(root.join(&names(&root)[0])).unwrap());
    let two = files
        .write(b"same".to_vec(), &MediaType("image/png".into()))
        .await
        .unwrap();
    assert_eq!((&one.iri, one.sha256), (&two.iri, two.sha256));
    assert_eq!(names(&root), [sha256_hex(b"same")]);
    #[cfg(unix)]
    assert_eq!(
        before,
        std::os::unix::fs::MetadataExt::ino(&fs::metadata(root.join(&names(&root)[0])).unwrap()),
        "not written a second time"
    );
}

#[tokio::test]
async fn a_damaged_file_is_refused_and_written_again() {
    let (_tmp, root, files) = fresh();
    let r = files.write(b"whole".to_vec(), &media()).await.unwrap();
    fs::write(root.join(sha256_hex(b"whole")), b"wh").unwrap();
    assert!(matches!(files.read(&r).await, Err(Error::Invalid(_))));
    files.write(b"whole".to_vec(), &media()).await.unwrap();
    assert_eq!(files.read(&r).await.unwrap(), b"whole");
    assert_eq!(names(&root).len(), 1);
}

#[tokio::test]
async fn only_a_checksum_names_a_file() {
    let (tmp, root, files) = fresh();
    let r = files.write(b"secret".to_vec(), &media()).await.unwrap();
    fs::write(tmp.path().join("a/b/outside"), b"secret").unwrap();
    let hex = sha256_hex(b"secret");
    for iri in [
        "urn:sha256:../outside".to_owned(),
        "urn:sha256:..%2Foutside".to_owned(),
        "file:///etc/passwd".to_owned(),
        format!("urn:sha256:{}", hex.to_uppercase()),
        format!("urn:sha256:{hex}0"),
        format!("urn:sha256:{}", &hex[..62]),
        format!("urn:sha1:{hex}"),
    ] {
        let f = FileRef {
            iri: Reference::parse(&iri).unwrap(),
            ..r.clone()
        };
        let got = files.read(&f).await;
        assert!(matches!(got, Err(Error::Unavailable(_))), "{iri}: {got:?}");
    }
    assert_eq!(names(&root), [hex]);
}

#[tokio::test]
async fn refusals_name_no_path() {
    let (tmp, root, files) = fresh();
    let r = files.write(b"x".to_vec(), &media()).await.unwrap();
    let at = root.join(sha256_hex(b"x"));
    fs::remove_file(&at).unwrap();
    assert_eq!(
        files.read(&r).await,
        Err(Error::Unavailable(format!(
            "no such file {}",
            r.iri.canonical()
        )))
    );
    fs::create_dir(&at).unwrap();
    let read = files.read(&r).await.unwrap_err();
    let written = files.write(b"x".to_vec(), &media()).await.unwrap_err();
    fs::write(tmp.path().join("plain"), b"").unwrap();
    let Err(opened) = DiskFiles::open(&tmp.path().join("plain")) else {
        panic!("a file is not a folder");
    };
    for e in [read, written, opened] {
        assert!(matches!(&e, Error::Unavailable(_)), "{e:?}");
        let text = e.to_string();
        assert!(!text.contains(tmp.path().to_str().unwrap()), "{text}");
        assert!(!text.contains("no such file"), "{text}");
    }
    assert_eq!(names(&root), [sha256_hex(b"x")], "no part file left behind");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn many_writers_at_once_leave_whole_files() {
    let (_tmp, root, _files) = fresh();
    let files = Arc::new(DiskFiles::open(&root).unwrap());
    let body = |n: u8| vec![n; 200_000];
    let writers: Vec<_> = (0..48_u8)
        .map(|i| {
            let files = Arc::clone(&files);
            tokio::spawn(async move {
                let r = files.write(body(i % 3), &media()).await.unwrap();
                assert_eq!(files.read(&r).await.unwrap(), body(i % 3));
            })
        })
        .collect();
    for w in writers {
        w.await.unwrap();
    }
    let mut want: Vec<String> = (0..3).map(|n| sha256_hex(&body(n))).collect();
    want.sort();
    assert_eq!(names(&root), want);
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn mode(p: &Path) -> u32 {
        fs::metadata(p).unwrap().permissions().mode() & 0o7777
    }

    #[tokio::test]
    async fn folder_and_files_are_private() {
        let (_tmp, root, files) = fresh();
        assert_eq!(mode(&root), 0o700);
        assert_eq!(mode(root.parent().unwrap()), 0o700, "made by us");
        files.write(b"p".to_vec(), &media()).await.unwrap();
        assert_eq!(mode(&root.join(sha256_hex(b"p"))), 0o600);
        fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
        DiskFiles::open(&root).unwrap();
        assert_eq!(mode(&root), 0o700);
    }

    #[tokio::test]
    async fn a_link_at_a_file_is_not_followed() {
        let (tmp, root, files) = fresh();
        let r = files.write(b"linked".to_vec(), &media()).await.unwrap();
        let (at, elsewhere) = (root.join(sha256_hex(b"linked")), tmp.path().join("else"));
        fs::rename(&at, &elsewhere).unwrap();
        symlink(&elsewhere, &at).unwrap();
        assert!(matches!(files.read(&r).await, Err(Error::Unavailable(_))));
        fs::write(&elsewhere, b"someone else's").unwrap();
        files.write(b"linked".to_vec(), &media()).await.unwrap();
        assert_eq!(fs::read(&elsewhere).unwrap(), b"someone else's");
        assert!(fs::symlink_metadata(&at).unwrap().is_file());
        assert_eq!(files.read(&r).await.unwrap(), b"linked");
    }

    #[tokio::test]
    async fn a_pipe_at_a_file_is_refused_without_waiting() {
        let (_tmp, root, files) = fresh();
        let r = files.write(b"pipe".to_vec(), &media()).await.unwrap();
        let at = root.join(sha256_hex(b"pipe"));
        fs::remove_file(&at).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&at).status();
        assert!(made.unwrap().success());
        assert!(matches!(files.read(&r).await, Err(Error::Unavailable(_))));
    }

    #[test]
    fn a_link_is_not_a_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let (real, link) = (tmp.path().join("real"), tmp.path().join("link"));
        fs::create_dir(&real).unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o755)).unwrap();
        symlink(&real, &link).unwrap();
        for tail in ["", "/", "/."] {
            let mut p = link.clone().into_os_string();
            p.push(tail);
            assert!(DiskFiles::open(Path::new(&p)).is_err(), "{p:?}");
        }
        assert_eq!(
            mode(&real),
            0o755,
            "the folder behind the link is untouched"
        );
    }
}
