//! `v5::Store::open_existing_encrypted`: opens an existing encrypted store, never creates, a wrong key is refused without a change, a
//! plain old file is told as `Plain` and left as it was (never encrypted in place), the key comes only through the `KeyProvider`.
//! Pattern: Scenario test (given a file, when it is looked at, then the typed answer and the bytes). The files live under the test
//! target (never `/tmp`) and go away on drop.
#![cfg(all(feature = "v5", feature = "testing"))]

use std::path::{Path, PathBuf};

use fs_objects::v5::{Domain, ExistingEncrypted, Store};
use fs_objects::{Cipher, EncryptionKey, StaticKeyProvider};

const T0: i64 = 1_794_823_200_000;

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let d =
            Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Self(d)
    }

    fn file(&self, name: &str) -> String {
        self.0.join(name).display().to_string()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The names in the folder, sorted.
fn names(dir: &Dir) -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(&dir.0)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    all.sort();
    all
}

fn keys(seed: u8) -> StaticKeyProvider {
    let bytes: Vec<u8> = (0u8..32).map(|i| i.wrapping_add(seed)).collect();
    StaticKeyProvider::new(EncryptionKey::new(Cipher::Aes256Gcm, bytes).unwrap())
}

const DOMAIN: Domain = Domain::new("ee", "the encrypted open-existing rows", &[], &[]);

async fn existing(path: &str, seed: u8) -> ExistingEncrypted {
    Store::open_existing_encrypted(path, &DOMAIN, T0, &keys(seed), "ee")
        .await
        .unwrap()
}

#[tokio::test]
async fn a_missing_file_is_absent_and_nothing_is_created() {
    let dir = Dir::new("ee-absent");
    let path = dir.file("none.db");
    assert!(matches!(
        existing(&path, 0).await,
        ExistingEncrypted::Absent
    ));
    assert!(!Path::new(&path).exists(), "nothing was created");
}

#[tokio::test]
async fn an_encrypted_store_opens_with_its_key() {
    let dir = Dir::new("ee-open");
    let path = dir.file("e.db");
    drop(
        Store::open_encrypted(&path, T0, &keys(0), "ee")
            .await
            .unwrap(),
    );
    let ExistingEncrypted::Open(_) = existing(&path, 0).await else {
        panic!("the right key opens the file");
    };
}

#[tokio::test]
async fn a_wrong_key_is_refused_and_the_file_stays_as_it_was() {
    let dir = Dir::new("ee-wrong");
    let path = dir.file("e.db");
    drop(
        Store::open_encrypted(&path, T0, &keys(0), "ee")
            .await
            .unwrap(),
    );
    let before = std::fs::read(&path).unwrap();
    let files = names(&dir);
    let answer = existing(&path, 7).await;
    assert!(
        matches!(answer, ExistingEncrypted::NotDecryptable),
        "{answer:?}"
    );
    assert_eq!(std::fs::read(&path).unwrap(), before, "not a byte changed");
    assert_eq!(
        names(&dir),
        files,
        "nothing was set aside and no file appeared"
    );
}

#[tokio::test]
async fn a_plain_old_file_is_told_plain_and_never_encrypted_in_place() {
    let dir = Dir::new("ee-plain");
    let path = dir.file("p.db");
    drop(Store::open(&path, T0).await.unwrap());
    let before = std::fs::read(&path).unwrap();
    let answer = existing(&path, 0).await;
    assert!(matches!(answer, ExistingEncrypted::Plain), "{answer:?}");
    assert_eq!(
        std::fs::read(&path).unwrap(),
        before,
        "the plain file is as it was"
    );
}

#[tokio::test]
async fn a_file_that_is_no_store_is_not_opened() {
    let dir = Dir::new("ee-junk");
    let path = dir.file("j.db");
    std::fs::write(&path, vec![0xAB_u8; 8192]).unwrap();
    let before = std::fs::read(&path).unwrap();
    let answer = existing(&path, 0).await;
    assert!(
        matches!(answer, ExistingEncrypted::NotDecryptable),
        "{answer:?}"
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

/// A 128-bit cipher is refused in the one place that applies the key to the engine (pair 1 ruling 24.12.): the open, the look and the
/// twin all say no, and nothing is created.
#[tokio::test]
async fn a_128_bit_cipher_is_refused_everywhere_and_creates_nothing() {
    let dir = Dir::new("ee-128");
    let path = dir.file("w.db");
    for cipher in [Cipher::Aes128Gcm, Cipher::Aegis128L] {
        let key = EncryptionKey::new(cipher, vec![7; 16]).unwrap();
        let weak = StaticKeyProvider::new(key);
        assert!(
            Store::open_encrypted(&path, T0, &weak, "ee").await.is_err(),
            "{cipher:?} open"
        );
        assert!(
            Store::inspect_encrypted(&path, &DOMAIN, &weak, "ee")
                .await
                .is_err(),
            "{cipher:?} look"
        );
        assert!(
            Store::open_existing_encrypted(&path, &DOMAIN, T0, &weak, "ee")
                .await
                .is_err(),
            "{cipher:?} twin"
        );
    }
    assert!(!Path::new(&path).exists(), "nothing was created");
}

/// The encrypted twin does not follow a link at the store path, and a name it cannot even look at is not "absent".
#[cfg(unix)]
#[tokio::test]
async fn a_link_at_the_store_path_is_not_opened() {
    let dir = Dir::new("ee-link");
    let real = dir.file("real.db");
    drop(
        Store::open_encrypted(&real, T0, &keys(0), "ee")
            .await
            .unwrap(),
    );
    let link = dir.file("link.db");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let answer = existing(&link, 0).await;
    assert!(
        matches!(answer, ExistingEncrypted::Unusable(_)),
        "{answer:?}"
    );
}

/// A4-K1: the file at the path is not the one the look saw (removed and made again, or swapped): the open is `Unusable`, never `Open`.
/// Unix only: Windows has no file identity here (it is `None` on both sides, written in the doc of `identity`).
#[cfg(unix)]
#[tokio::test]
async fn a_file_that_changed_during_the_open_is_not_opened() {
    let dir = Dir::new("ee-changed");
    let first = dir.file("first.db");
    let second = dir.file("second.db");
    for f in [&first, &second] {
        drop(Store::open_encrypted(f, T0, &keys(0), "ee").await.unwrap());
    }
    let looked_at = Store::file_identity_for_tests(&first);
    assert!(looked_at.is_some());
    // the same file: open
    let same =
        Store::open_encrypted_after_identity_for_tests(&first, T0, &keys(0), "ee", looked_at)
            .await
            .unwrap();
    assert!(matches!(same, ExistingEncrypted::Open(_)), "{same:?}");
    // another file at the path than the one that was looked at
    let other =
        Store::open_encrypted_after_identity_for_tests(&second, T0, &keys(0), "ee", looked_at)
            .await
            .unwrap();
    assert!(matches!(other, ExistingEncrypted::Unusable(_)), "{other:?}");
}

/// A4-K3: only a regular file has an identity: a link and a folder have none, so a link put in between is refused on Unix.
#[cfg(unix)]
#[tokio::test]
async fn only_a_regular_file_has_an_identity() {
    let dir = Dir::new("ee-identity");
    let real = dir.file("real.db");
    drop(
        Store::open_encrypted(&real, T0, &keys(0), "ee")
            .await
            .unwrap(),
    );
    let link = dir.file("link.db");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let folder = dir.file("folder.db");
    std::fs::create_dir(&folder).unwrap();
    assert!(Store::file_identity_for_tests(&real).is_some());
    assert!(Store::file_identity_for_tests(&link).is_none());
    assert!(Store::file_identity_for_tests(&folder).is_none());
    assert!(Store::file_identity_for_tests(&dir.file("none.db")).is_none());
}
