//! [`Origin`] and [`By`]: where a change comes from and who asks for it.
//!
//! Pattern: Value Object (`Origin`) + Parameter Object (`By`) — the store gets the person with EVERY call (ADR 0104 E1).

use fs_kernel_types::PersonRef;
use serde::{Deserialize, Serialize};

/// Pattern: Value Object – origin of a change; every part except the person (kept in [`By`]) may be empty
/// (single place, mesh, no server needed).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Origin {
    /// The program that wrote.
    pub program: String,
    /// The instance of that program.
    pub instance: String,
    /// The device.
    pub device: String,
}

impl Origin {
    /// An origin with all three parts.
    pub fn new(
        program: impl Into<String>,
        instance: impl Into<String>,
        device: impl Into<String>,
    ) -> Self {
        Self {
            program: program.into(),
            instance: instance.into(),
            device: device.into(),
        }
    }
}

/// Pattern: Parameter Object – who writes, for whom, from where, in which run. The driver gets the person with every
/// call (0104 E1, S3 C1).
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct By {
    /// IRI/identifier of the acting person or program (as in `Activity::actor`).
    pub actor: String,
    /// The owner the written objects belong to.
    pub owner: PersonRef,
    /// Where the change comes from.
    pub origin: Origin,
    /// The run (context) of `step`.
    pub context: Option<String>,
    /// The step inside `context`: the same pair is written once (idempotent repetition).
    pub step: Option<String>,
    /// The fingerprint of the request behind `step` (SHA-256 hex, set by [`By::step_for`]); `None` = unknown.
    pub print: Option<String>,
    /// The key of the command this write is (`note.create`); stored on the head of the unit. `None` = not named.
    pub command: Option<String>,
}

impl By {
    /// Actor and owner, no origin, no step.
    pub fn new(actor: impl Into<String>, owner: PersonRef) -> Self {
        Self {
            actor: actor.into(),
            owner,
            origin: Origin::default(),
            context: None,
            step: None,
            print: None,
            command: None,
        }
    }
    /// Builder: name the command this write is (stored with the head of its unit, read back by `Activity::command`).
    #[must_use]
    pub fn command(mut self, key: &str) -> Self {
        self.command = Some(key.into());
        self
    }
    /// Builder: set the origin.
    #[must_use]
    pub fn origin(mut self, o: Origin) -> Self {
        self.origin = o;
        self
    }
    /// Builder: set run and step, without a fingerprint of the request.
    #[must_use]
    #[deprecated(
        note = "use `step_for`: a step without the fingerprint of its request cannot tell a repetition from another request"
    )]
    pub fn step(mut self, run: &str, step: &str) -> Self {
        self.context = Some(run.into());
        self.step = Some(step.into());
        self
    }
    /// Pattern: Idempotent Receiver with Request Fingerprint (IETF idempotency-key draft §2.7) – set run and step and
    /// the fingerprint of `request` (what the caller asked for, as stable bytes: not the writes, which carry fresh
    /// ids and times). The same `(run, step)` with the same actor and the same request is a repetition; with another
    /// actor or another request the store answers `Outcome::StepReused` and writes nothing.
    #[must_use]
    pub fn step_for(mut self, run: &str, step: &str, request: &[u8]) -> Self {
        self.context = Some(run.into());
        self.step = Some(step.into());
        self.print = Some(crate::digest::sha256_hex(request));
        self
    }
}
