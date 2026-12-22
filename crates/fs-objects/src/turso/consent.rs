//! The migration guard: which steps a file still needs, whether any of them cannot be undone, and the person's consent to exactly
//! that plan. A store never changes a stored shape without it (the one door: `OpenOptions::with_migration_consent`).
//!
//! Pattern: Command list as data (the steps are a table; the plan is computed from it, the code of a step decides nothing about asking).

use super::schema::SCHEMA_VERSION;

/// Whether an older fs-objects can still read the file after a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Reversibility {
    /// An older version still reads the file.
    Reversible,
    /// An older version refuses the file as "newer": the way back is the snapshot.
    OneWay,
}

/// One schema step: from the version before it to the version after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct MigrationStep {
    /// The version the step starts from.
    pub from: i64,
    /// The version the step ends at.
    pub to: i64,
    /// Whether an older version can still read the result.
    pub reversibility: Reversibility,
}

/// Every step of the chain, in order. Each adds columns or moves rows, and a file of the next schema is refused by the older
/// version, so each is one-way; a later step that an older version still reads says `Reversible` here.
pub const STEPS: [MigrationStep; 5] = [
    MigrationStep {
        from: 1,
        to: 2,
        reversibility: Reversibility::OneWay,
    },
    MigrationStep {
        from: 2,
        to: 4,
        reversibility: Reversibility::OneWay,
    },
    MigrationStep {
        from: 4,
        to: 5,
        reversibility: Reversibility::OneWay,
    },
    MigrationStep {
        from: 5,
        to: 6,
        reversibility: Reversibility::OneWay,
    },
    MigrationStep {
        from: 6,
        to: 7,
        reversibility: Reversibility::OneWay,
    },
];

/// What an open would do to a file of version `from`: the steps, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigrationPlan {
    from: i64,
    steps: Vec<MigrationStep>,
}

impl MigrationPlan {
    /// The plan for a file at version `current`. A new database (0) is created whole, not migrated: it has no steps.
    #[must_use]
    pub fn from_version(current: i64) -> Self {
        let steps = if current == 0 {
            Vec::new()
        } else {
            STEPS.iter().copied().filter(|s| s.to > current).collect()
        };
        Self {
            from: current,
            steps,
        }
    }

    /// Nothing to do.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// The version the file has now.
    #[must_use]
    pub fn from(&self) -> i64 {
        self.from
    }

    /// The version the file has afterwards.
    #[must_use]
    pub fn to(&self) -> i64 {
        SCHEMA_VERSION
    }

    /// Whether any step cannot be undone by an older version.
    #[must_use]
    pub fn one_way(&self) -> bool {
        self.steps
            .iter()
            .any(|s| s.reversibility == Reversibility::OneWay)
    }
}

/// The person's yes to ONE plan, from this version to that: a later version cannot ride on an old consent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MigrationConsent {
    from: i64,
    to: i64,
}

impl MigrationConsent {
    /// The consent to exactly `plan`.
    #[must_use]
    pub fn to(plan: &MigrationPlan) -> Self {
        Self {
            from: plan.from(),
            to: plan.to(),
        }
    }

    /// The consent to go from `from` to `to`.
    #[must_use]
    pub fn between(from: i64, to: i64) -> Self {
        Self { from, to }
    }

    /// Whether this is the consent to exactly `plan`.
    #[must_use]
    pub fn covers(&self, plan: &MigrationPlan) -> bool {
        self.from == plan.from() && self.to == plan.to()
    }
}

/// What an open does when the file needs steps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum MigrationPolicy {
    /// Refuse (`Error::MigrationNeedsConsent`) and change nothing, unless the consent covers the plan.
    #[default]
    AskFirst,
    /// No question. A snapshot is still taken before a one-way step of a file store.
    Allow,
}

/// How much room and how many snapshots: data, with floors no caller may go under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnapshotRules {
    /// Free space that must remain after the copy, in bytes (at least [`Self::MARGIN_FLOOR`]).
    pub margin: u64,
}

impl SnapshotRules {
    /// The lowest margin: one mebibyte.
    pub const MARGIN_FLOOR: u64 = 1 << 20;

    /// The shipped default: sixteen mebibytes.
    #[must_use]
    pub const fn shipped() -> Self {
        Self { margin: 16 << 20 }
    }

    /// With this margin, raised to the floor when it is lower.
    #[must_use]
    pub const fn with_margin(margin: u64) -> Self {
        Self {
            margin: if margin < Self::MARGIN_FLOOR {
                Self::MARGIN_FLOOR
            } else {
                margin
            },
        }
    }
}
