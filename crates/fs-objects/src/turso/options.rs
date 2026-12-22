//! Options for opening a [`TursoStore`](super::TursoStore).
//!
//! Pattern: Strategy (configuration) — the optional `KeyProvider` selects the at-rest
//! encryption strategy without the store knowing where keys come from.

use std::sync::Arc;

use super::consent::{MigrationConsent, MigrationPolicy, SnapshotRules};
use crate::{KeyProvider, PersonRef};

/// Options for opening a [`TursoStore`](super::TursoStore).
#[derive(Clone)]
#[non_exhaustive]
pub struct OpenOptions {
    /// Name handed to the key provider (default `"fs-objects"`).
    pub store_name: String,
    /// If set, the database file (and WAL) is encrypted with this key (ADR 0024).
    pub key_provider: Option<Arc<dyn KeyProvider>>,
    /// ADR 0029: sensitive objects are only accepted by an encrypted store.
    /// Set `true` to opt out (e.g. tests, or when the volume itself is encrypted).
    pub allow_sensitive_unencrypted: bool,
    /// Capacity of the change-stream channel.
    pub subscribe_capacity: usize,
    /// The owner of the store: every object and activity written belongs to this person. `write_by` refuses
    /// without it; there is no empty owner and no default one. Existing rows of an older file get it on the
    /// first open.
    pub owner: Option<PersonRef>,
    /// What an open does when the file needs migration steps: ask first (the default) or go on.
    pub migration_policy: MigrationPolicy,
    /// The person's yes to exactly one plan (from, to); with `AskFirst` it is the only way past the question.
    pub migration_consent: Option<MigrationConsent>,
    /// Room and margin for the snapshot a file store takes before a one-way step.
    pub snapshots: SnapshotRules,
}

impl OpenOptions {
    /// Builder: set the key provider (an encrypted store).
    #[must_use]
    pub fn with_key_provider(mut self, provider: Arc<dyn KeyProvider>) -> Self {
        self.key_provider = Some(provider);
        self
    }

    /// Builder: accept sensitive objects in an unencrypted store (ADR 0029 opt-out).
    #[must_use]
    pub fn with_sensitive_unencrypted(mut self) -> Self {
        self.allow_sensitive_unencrypted = true;
        self
    }

    /// Builder: the person's consent to exactly this migration (see [`MigrationPlan`]).
    #[must_use]
    pub fn with_migration_consent(mut self, consent: MigrationConsent) -> Self {
        self.migration_consent = Some(consent);
        self
    }

    /// Builder: no question before a migration (a snapshot of a file store is still taken first).
    #[must_use]
    pub fn with_migration_allowed(mut self) -> Self {
        self.migration_policy = MigrationPolicy::Allow;
        self
    }

    /// Builder: the room the snapshot needs (the margin is raised to its floor).
    #[must_use]
    pub fn with_snapshot_margin(mut self, margin: u64) -> Self {
        self.snapshots = SnapshotRules::with_margin(margin);
        self
    }

    /// Builder: set the owner of the store.
    #[must_use]
    pub fn with_owner(mut self, owner: PersonRef) -> Self {
        self.owner = Some(owner);
        self
    }
}

impl Default for OpenOptions {
    fn default() -> Self {
        Self {
            store_name: "fs-objects".into(),
            key_provider: None,
            allow_sensitive_unencrypted: false,
            subscribe_capacity: 1024,
            owner: None,
            migration_policy: MigrationPolicy::AskFirst,
            migration_consent: None,
            snapshots: SnapshotRules::shipped(),
        }
    }
}
