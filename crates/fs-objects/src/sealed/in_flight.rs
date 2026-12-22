//! Kit row: a call in flight keeps the start lock (a `seal()` during it does not free the file for a second start).
//! Pattern: Conformance kit - the handle a call holds is taken by hand, so the call can be "slow" for as long as the row wants.

use std::sync::Arc;
use std::time::Duration;

use super::{Create, SealedError, SealedStore};
use crate::{Cipher, EncryptionKey, KeyProvider, StaticKeyProvider};

fn keys() -> Arc<dyn KeyProvider> {
    let key = EncryptionKey::new(Cipher::Aes256Gcm, (0_u8..32).collect()).expect("a key");
    Arc::new(StaticKeyProvider::new(key))
}

fn sealed(path: &std::path::Path) -> SealedStore {
    SealedStore::sealed(path, Create::May).owned_by(crate::testing::owner())
}

#[tokio::test]
async fn seal_during_a_call_in_flight_keeps_the_file_locked_until_the_call_ends() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v.db");
    let first = sealed(&path);
    first.unseal(keys()).await.expect("opens");
    let in_flight = first.open().expect("a call takes the open state");
    first.seal();
    assert!(first.is_sealed(), "new calls are refused at once");
    let second = sealed(&path).waiting(Duration::from_millis(100));
    assert_eq!(
        second.unseal(keys()).await,
        Err(SealedError::Busy),
        "the call in flight still holds the file, no second writer"
    );
    drop(in_flight);
    second.unseal(keys()).await.expect("free after the call");
}
