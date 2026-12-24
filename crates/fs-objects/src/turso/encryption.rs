//! Maps a [`KeyProvider`](crate::KeyProvider) onto Turso's page encryption.
//!
//! Pattern: Strategy — the key provider is the strategy for obtaining the key; this module is
//! the adapter that applies the result to the Turso builder.

use super::options::OpenOptions;
use crate::{KeyProvider, Result};

/// Configure `b` for encryption if the options carry a key provider.
/// Returns the builder and whether encryption is on.
///
/// Our own key and hex text are wiped when this function ends; the one hex `String` that Turso's
/// `EncryptionOpts` needs is a copy that Turso owns (not wiped by us).
pub(super) fn configure(b: turso::Builder, opts: &OpenOptions) -> Result<(turso::Builder, bool)> {
    let Some(kp) = &opts.key_provider else {
        return Ok((b, false));
    };
    Ok((apply(b, kp.as_ref(), &opts.store_name)?, true))
}

/// Switch `b` to encryption with the key that `kp` gives for `store_name` (shared by the v4 and the v5 store).
pub(crate) fn apply(
    b: turso::Builder,
    kp: &dyn KeyProvider,
    store_name: &str,
) -> Result<turso::Builder> {
    let key = kp.key_for(store_name)?;
    // the ONE place that decides which ciphers a store may use (pair 1 ruling 24.12.): only the 256-bit ones; this serves `open`,
    // `open_encrypted`, `inspect_encrypted` and `open_existing_encrypted` alike
    if !matches!(
        key.cipher(),
        crate::Cipher::Aes256Gcm | crate::Cipher::Aegis256
    ) {
        return Err(crate::Error::Key(format!(
            "{:?} is refused for a store: use Aes256Gcm or Aegis256",
            key.cipher()
        )));
    }
    let hex = key.hex();
    Ok(b.experimental_encryption(true)
        .with_encryption(turso::EncryptionOpts {
            cipher: key.cipher().turso_name().into(),
            hexkey: hex.expose_secret().clone(),
        }))
}
