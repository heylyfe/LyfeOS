//! Verified repair and rollback core for LyfeOS (P4).
//!
//! Recovery never trusts a return code. Every step is followed by a fresh
//! read of the real state, and only a matching read counts as success. Every
//! change needs a [`Confirmation`] bound to the exact [`Plan`] the user saw.
//! See `docs/recovery/DESIGN.md`.

#![forbid(unsafe_code)]

mod engine;
mod journal;
mod model;
mod plan;
mod report;
mod scan;
mod sources;

pub mod snapshot;
pub mod things;

pub mod adapters;

pub use engine::Recovery;
pub use journal::{
    FileJournal, Journal, JournalContents, JournalEntry, JournalError, MemoryJournal,
    JOURNAL_FORMAT,
};
pub use model::{
    ChangeKind, ConfigChange, ConfigRead, Expected, Observation, ReleaseRef, RetainedRelease, Value,
};
pub use plan::{Action, Confirmation, Plan, PlanError, RecoveryRequest, Step};
pub use report::{InterruptedCheck, RecoveryReport, Refusal, RunStatus, StepOutcome, StepReport};
pub use scan::{Finding, HealthReport};
pub use sources::{ConfigHistory, PrivilegeConsent, ReleaseStore, SourceError};
