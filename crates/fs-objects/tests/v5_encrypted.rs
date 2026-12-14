//! `v5::Store::open_encrypted`: not readable without the key, readable with it, a wrong key is refused, and the
//! content does not stand as plain text in the file or its WAL (page 1 / the header may be plain, ADR 0108 E2; the
//! needle lives in user data, not there). The files live under the test target (never `/tmp`) and go away on drop.
#![cfg(feature = "v5")]

use std::path::{Path, PathBuf};

use fs_kernel_objects::v5::Store;
use fs_kernel_objects::{Cipher, EncryptionKey, StaticKeyProvider};

const T0: i64 = 1_794_823_200_000;
const NEEDLE: &str = "needle-ts2pre-7f3a91c4e2b8d605-ZQXJ";

/// A folder under `CARGO_TARGET_TMPDIR`, emptied first and removed on drop (also while a panic unwinds).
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

fn keys(seed: u8) -> StaticKeyProvider {
    let bytes: Vec<u8> = (0u8..32).map(|i| i.wrapping_add(seed)).collect();
    StaticKeyProvider::new(EncryptionKey::new(Cipher::Aes256Gcm, bytes).unwrap())
}

/// Create the table and write one row holding the needle.
async fn write_needle(s: &Store) {
    let c = s.begin().await.unwrap();
    let r = async {
        c.run("CREATE TABLE ts2_probe (id INTEGER PRIMARY KEY, body TEXT NOT NULL)")
            .await?;
        c.run(&format!(
            "INSERT INTO ts2_probe (id, body) VALUES (1, '{NEEDLE}')"
        ))
        .await
    }
    .await;
    c.finish(r).await.unwrap();
}

/// What the needle row reads as.
async fn read_needle(s: &Store) -> Option<String> {
    let c = s.read().await;
    let rows = c
        .query("SELECT body FROM ts2_probe", Vec::new())
        .await
        .ok()?;
    let row = rows.first()?;
    fs_kernel_objects::v5::codec::get_text(row, 0).ok()
}

/// Whether any file of the folder (database, WAL, ...) holds the needle as plain bytes.
fn needle_on_disk(dir: &Dir) -> bool {
    std::fs::read_dir(&dir.0).unwrap().any(|e| {
        let b = std::fs::read(e.unwrap().path()).unwrap();
        b.windows(NEEDLE.len()).any(|w| w == NEEDLE.as_bytes())
    })
}

#[tokio::test]
async fn needle_is_not_plain_on_disk_but_is_in_an_unencrypted_store() {
    // negative control: the same write in a plain store IS visible, so the search can see it
    let plain = Dir::new("v5enc-plain");
    {
        let s = Store::open(&plain.file("p.db"), T0).await.unwrap();
        write_needle(&s).await;
    }
    assert!(
        needle_on_disk(&plain),
        "control: a plain store holds the needle"
    );

    let dir = Dir::new("v5enc-needle");
    {
        let s = Store::open_encrypted(&dir.file("e.db"), T0, &keys(0), "ts2")
            .await
            .unwrap();
        write_needle(&s).await;
        // the WAL is searched too: nothing is checkpointed on purpose
        assert_eq!(read_needle(&s).await.as_deref(), Some(NEEDLE));
    }
    assert!(!needle_on_disk(&dir), "the needle stands in plain text");
}

#[tokio::test]
async fn readable_with_the_right_key_after_reopen() {
    let dir = Dir::new("v5enc-reopen");
    let path = dir.file("e.db");
    {
        let s = Store::open_encrypted(&path, T0, &keys(0), "ts2")
            .await
            .unwrap();
        write_needle(&s).await;
    }
    let s = Store::open_encrypted(&path, T0, &keys(0), "ts2")
        .await
        .unwrap();
    assert_eq!(read_needle(&s).await.as_deref(), Some(NEEDLE));
}

#[tokio::test]
async fn not_readable_without_the_key() {
    let dir = Dir::new("v5enc-nokey");
    let path = dir.file("e.db");
    {
        let s = Store::open_encrypted(&path, T0, &keys(0), "ts2")
            .await
            .unwrap();
        write_needle(&s).await;
    }
    // opening plain either fails or yields a store that cannot read the data
    assert!(
        Store::open(&path, T0).await.is_err(),
        "a plain open of an encrypted file must fail"
    );
}

#[tokio::test]
async fn a_wrong_key_is_refused() {
    let dir = Dir::new("v5enc-wrong");
    let path = dir.file("e.db");
    {
        let s = Store::open_encrypted(&path, T0, &keys(0), "ts2")
            .await
            .unwrap();
        write_needle(&s).await;
    }
    assert!(
        Store::open_encrypted(&path, T0, &keys(7), "ts2")
            .await
            .is_err(),
        "a wrong key must be refused at open"
    );
}
