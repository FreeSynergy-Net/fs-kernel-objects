//! The sealed store: no store while sealed, the encrypted Turso file while open.
//!
//! Pattern: Decorator + State - see [`SealedStore`].

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use tokio::sync::broadcast;
use tokio::task::JoinHandle;

use super::SealedError;
use super::lock::{DEFAULT_WAIT, StartLock};
use super::plain::{is_plaintext, open_failed};
use crate::{Activity, ChangeFeed, Error, KeyProvider, OpenOptions, PersonRef, Result, TursoStore};

/// Whether a missing file may be made on opening.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Create {
    /// A missing file is made (a new store, a new key is the provider's business).
    May,
    /// A missing file is refused as [`SealedError::Missing`], before any key is asked and before any file is made.
    Never,
}

/// The open state: the store, the lock that keeps the file, and the task that relays the feed.
struct Live {
    store: Arc<TursoStore>,
    _lock: StartLock,
    relay: JoinHandle<()>,
}

impl Drop for Live {
    fn drop(&mut self) {
        self.relay.abort();
    }
}

/// A handle on the open store that keeps the start lock alive for as long as it exists.
pub(super) struct Open(Arc<Live>);

impl std::ops::Deref for Open {
    type Target = TursoStore;
    fn deref(&self) -> &TursoStore {
        &self.0.store
    }
}

/// Pattern: Decorator + State - the encrypted Turso store of one file that is closed until [`SealedStore::unseal`] and closed again by
/// [`SealedStore::seal`]. Sealed, every call answers [`Error::Sealed`] and the store tells nothing about the file. It is a [`crate::Store`]
/// (through the focused traits), so a host takes it like any other. `is_encrypted` is always true: it cannot be built over a plain file.
pub struct SealedStore {
    path: PathBuf,
    create: Create,
    wait: Duration,
    owner: Option<PersonRef>,
    state: RwLock<Option<Arc<Live>>>,
    feed: broadcast::Sender<Activity>,
}

impl SealedStore {
    /// A sealed store of the file `path`; nothing is read, locked or made until [`Self::unseal`].
    #[must_use]
    pub fn sealed(path: impl Into<PathBuf>, create: Create) -> Self {
        Self {
            path: path.into(),
            create,
            wait: DEFAULT_WAIT,
            owner: None,
            state: RwLock::new(None),
            feed: broadcast::channel(256).0,
        }
    }

    /// The same, with an own cap for the wait on the start lock.
    #[must_use]
    pub fn waiting(mut self, wait: Duration) -> Self {
        self.wait = wait;
        self
    }

    /// The store is OWNED by `owner` from its first open (a store with no owner accepts no write).
    #[must_use]
    pub fn owned_by(mut self, owner: PersonRef) -> Self {
        self.owner = Some(owner);
        self
    }

    /// The file this store opens.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether the store is closed.
    #[must_use]
    pub fn is_sealed(&self) -> bool {
        self.live().is_none()
    }

    /// Open the file with the key `keys` gives. Opening an open store is a no-op.
    ///
    /// # Errors
    /// [`SealedError`]: busy, missing, a plain file, no key, a wrong key, I/O or an engine refusal. The store stays sealed.
    pub async fn unseal(&self, keys: Arc<dyn KeyProvider>) -> std::result::Result<(), SealedError> {
        if !self.is_sealed() {
            return Ok(());
        }
        let exists = |p: &Path| p.try_exists().map_err(|_| SealedError::Io);
        // A first look, only so that a refusal makes not even a lock file; the one that counts is made again under the lock.
        if self.create == Create::Never && !exists(&self.path)? {
            return Err(SealedError::Missing);
        }
        let lock = StartLock::acquire(&self.path, self.wait).await?;
        let there = exists(&self.path)?;
        if !there && self.create == Create::Never {
            return Err(SealedError::Missing);
        }
        if there && is_plaintext(&self.path) {
            return Err(SealedError::PlaintextFile);
        }
        let mut options = OpenOptions::default().with_key_provider(keys);
        if let Some(owner) = &self.owner {
            options = options.with_owner(owner.clone());
        }
        let store = TursoStore::open_with(&self.path, options)
            .await
            .map_err(|e| open_failed(&e))?;
        if !store.is_encrypted() {
            return Err(SealedError::PlaintextFile);
        }
        let store = Arc::new(store);
        let relay = tokio::spawn(relay(ChangeFeed::subscribe(&*store), self.feed.clone()));
        *self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Arc::new(Live {
            store,
            _lock: lock,
            relay,
        }));
        Ok(())
    }

    /// Close the store: the inner store, the lock and the key are dropped. A call in flight keeps the store AND the start lock until it ends (the file is not free for another start before).
    pub fn seal(&self) {
        *self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }

    fn live(&self) -> Option<Arc<Live>> {
        self.state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// The open store, or the one refusal of a sealed one. The handle holds the WHOLE open state (store and start lock), so a `seal()`
    /// during a call in flight does not free the file: the lock goes with the last holder.
    pub(super) fn open(&self) -> Result<Open> {
        self.live().map(Open).ok_or(Error::Sealed)
    }

    /// The feed of this store: it stays the same across `seal` and `unseal`, so a subscriber made before the first unseal sees the events.
    pub(super) fn feed(&self) -> broadcast::Receiver<Activity> {
        self.feed.subscribe()
    }
}

/// Relay the inner feed into the store's own until the inner one ends or the store is sealed (the task is aborted).
async fn relay(mut from: broadcast::Receiver<Activity>, to: broadcast::Sender<Activity>) {
    loop {
        match from.recv().await {
            Ok(activity) => {
                let _ = to.send(activity);
            }
            Err(broadcast::error::RecvError::Lagged(_)) => {}
            Err(broadcast::error::RecvError::Closed) => break,
        }
    }
}
