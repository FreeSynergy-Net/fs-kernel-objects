//! The sealed store: closed by construction, opened only by its key, closed again on demand (kit rows S2, S3, S6, S8 of the vault note).
//! Pattern: Conformance kit - one row per refusal and per state.

use std::sync::Arc;

use fs_object::ObjectId;
use fs_objects::sealed::{Create, SealedError, SealedStore, lock_path};
use fs_objects::*;

mod common;
use common::*;

fn keys() -> Arc<dyn KeyProvider> {
    Arc::new(StaticKeyProvider::new(key()))
}

fn other_keys() -> Arc<dyn KeyProvider> {
    let other = EncryptionKey::new(Cipher::Aes256Gcm, vec![7_u8; 32]).expect("a key");
    Arc::new(StaticKeyProvider::new(other))
}

fn sealed(path: &std::path::Path, create: Create) -> SealedStore {
    SealedStore::sealed(path, create).owned_by(fs_objects::testing::owner())
}

#[tokio::test]
async fn s2_a_sealed_store_answers_one_refusal_to_every_call_and_tells_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let store = sealed(&dir.path().join("v.db"), Create::May);
    assert!(store.is_sealed());
    assert!(StoreInfo::is_encrypted(&store));
    assert!(matches!(
        store.get(ObjectId::new()).await,
        Err(Error::Sealed)
    ));
    assert!(matches!(
        store.put(card("Pat"), ME).await,
        Err(Error::Sealed)
    ));
    assert!(matches!(
        store.query(&Query::default()).await,
        Err(Error::Sealed)
    ));
    assert!(matches!(
        store.count(&Query::default()).await,
        Err(Error::Sealed)
    ));
    assert!(matches!(
        store.activities(&ActivityFilter::default()).await,
        Err(Error::Sealed)
    ));
    assert!(matches!(store.log_stats().await, Err(Error::Sealed)));
    assert!(!dir.path().join("v.db").exists(), "sealing makes no file");
}

#[tokio::test]
async fn s6_unseal_serves_seal_closes_again_and_the_data_survives() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v.db");
    let store = sealed(&path, Create::May);
    let mut feed = store.subscribe();
    store.unseal(keys()).await.expect("opens");
    let o = card("Pat");
    let id = o.envelope.id;
    store.put(o, ME).await.expect("writes");
    assert!(
        feed.try_recv().is_ok() || feed.recv().await.is_ok(),
        "a subscriber made while sealed sees the event"
    );
    store.seal();
    assert!(store.is_sealed());
    assert!(matches!(store.get(id).await, Err(Error::Sealed)));
    store.unseal(keys()).await.expect("opens again");
    assert!(store.get(id).await.expect("reads").is_some());
}

#[tokio::test]
async fn s3_a_wrong_key_is_wrong_key_and_the_file_is_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v.db");
    let first = sealed(&path, Create::May);
    first.unseal(keys()).await.expect("opens");
    first.put(card("Pat"), ME).await.expect("writes");
    first.seal();
    drop(first);
    let before = std::fs::read(&path).unwrap();
    let again = sealed(&path, Create::Never);
    assert_eq!(again.unseal(other_keys()).await, Err(SealedError::WrongKey));
    assert!(again.is_sealed());
    assert!(matches!(
        again.get(ObjectId::new()).await,
        Err(Error::Sealed)
    ));
    assert_eq!(
        std::fs::read(&path).unwrap(),
        before,
        "a wrong key leaves the file byte for byte"
    );
}

#[tokio::test]
async fn s8_a_plain_file_is_refused_and_never_opened() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plain.db");
    {
        let opts = OpenOptions::default().with_sensitive_unencrypted();
        let plain = TursoStore::open_with(&path, opts).await.unwrap();
        drop(plain);
    }
    let before = std::fs::read(&path).unwrap();
    let store = sealed(&path, Create::Never);
    assert_eq!(store.unseal(keys()).await, Err(SealedError::PlaintextFile));
    assert!(store.is_sealed());
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[tokio::test]
async fn a_missing_file_under_create_never_is_missing_and_makes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("none.db");
    let store = sealed(&path, Create::Never);
    assert_eq!(store.unseal(keys()).await, Err(SealedError::Missing));
    assert!(!path.exists());
    assert!(
        !lock_path(&path).exists(),
        "a refusal makes not even a lock file"
    );
}

#[tokio::test]
async fn a_second_holder_of_the_same_file_is_busy_until_the_first_seals() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v.db");
    let first = sealed(&path, Create::May);
    first.unseal(keys()).await.expect("opens");
    let second = sealed(&path, Create::May).waiting(std::time::Duration::from_millis(100));
    assert_eq!(second.unseal(keys()).await, Err(SealedError::Busy));
    first.seal();
    second
        .unseal(keys())
        .await
        .expect("free after the first sealed");
}

#[tokio::test]
async fn every_refusal_has_one_stable_word() {
    for (e, code) in [
        (SealedError::KeyMissing, "key-missing"),
        (SealedError::WrongKey, "wrong-key"),
        (SealedError::PlaintextFile, "plaintext-file"),
        (SealedError::Busy, "busy"),
        (SealedError::Missing, "missing"),
        (SealedError::Io, "io"),
        (SealedError::Store, "store"),
    ] {
        assert_eq!(e.code(), code);
        assert!(SealedError::CODES.contains(&code));
    }
}
