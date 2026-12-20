use crate::model::{Expected, Observation, ReleaseRef, Value};
use crate::sources::{PrivilegeConsent, SourceError};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::error::Error;
use std::fmt;

const FINGERPRINT_DOMAIN: &[u8] = b"lyfeos-recovery-plan-v1\n";

/// What the user asked Recovery to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecoveryRequest {
    /// Undo one recorded configuration change.
    RevertConfigChange { source: String, change_id: u64 },
    /// Write the value the source last recorded, when the real value drifted.
    ReapplyRecorded { source: String, key: String },
    /// Write the key's schema default.
    ResetToDefault { source: String, key: String },
    /// Activate an earlier retained release. `to: None` picks the newest
    /// signed release older than the active one.
    RollbackRelease {
        application: String,
        to: Option<String>,
    },
    /// The active release does not verify: activate the newest retained
    /// signed release that does, trying older ones in order.
    RepairRelease { application: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    RevertConfigChange {
        source: String,
        change_id: u64,
        key: String,
        restore: Value,
    },
    ReapplyRecorded {
        source: String,
        key: String,
        value: Value,
    },
    ResetToDefault {
        source: String,
        key: String,
        value: Value,
    },
    RollbackRelease {
        application: String,
        target: ReleaseRef,
    },
    RepairRelease {
        application: String,
        candidates: Vec<ReleaseRef>,
    },
}

impl Action {
    pub(crate) fn subject(&self) -> (bool, &str, &str) {
        match self {
            Self::RevertConfigChange { source, key, .. }
            | Self::ReapplyRecorded { source, key, .. }
            | Self::ResetToDefault { source, key, .. } => (true, source, key),
            Self::RollbackRelease { application, .. } | Self::RepairRelease { application, .. } => {
                (false, application, "")
            }
        }
    }
}

impl fmt::Display for Action {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RevertConfigChange {
                source,
                change_id,
                key,
                restore,
            } => write!(
                formatter,
                "Revert {source} change #{change_id} ({key}) back to {restore}"
            ),
            Self::ReapplyRecorded { source, key, value } => write!(
                formatter,
                "Re-apply the recorded {source} value for {key}: {value}"
            ),
            Self::ResetToDefault { source, key, value } => {
                write!(formatter, "Reset {source} {key} to its default {value}")
            }
            Self::RollbackRelease {
                application,
                target,
            } => write!(formatter, "Roll {application} back to {target}"),
            Self::RepairRelease {
                application,
                candidates,
            } => {
                write!(
                    formatter,
                    "Repair {application}: activate the first of these retained releases that verifies: "
                )?;
                for (index, candidate) in candidates.iter().enumerate() {
                    if index > 0 {
                        formatter.write_str(", ")?;
                    }
                    write!(formatter, "{candidate}")?;
                }
                Ok(())
            }
        }
    }
}

/// One step of a plan: what was seen, what will be done, what must be true after.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub action: Action,
    pub precondition: Observation,
    pub expected: Expected,
    pub privileged: bool,
    /// How the user can undo this step afterwards.
    pub undo: String,
}

/// An immutable recovery plan. Its fingerprint covers every field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    steps: Vec<Step>,
    fingerprint: [u8; 32],
}

impl Plan {
    pub(crate) fn new(steps: Vec<Step>) -> Self {
        let fingerprint = fingerprint(&steps);
        Self { steps, fingerprint }
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    pub fn fingerprint(&self) -> [u8; 32] {
        self.fingerprint
    }

    pub fn fingerprint_hex(&self) -> String {
        to_hex(&self.fingerprint)
    }

    pub fn needs_privilege(&self) -> bool {
        self.steps.iter().any(|step| step.privileged)
    }

    /// Plain-language summary to show before asking for confirmation.
    pub fn summary(&self) -> String {
        let mut text = format!("Recovery plan {}\n", self.fingerprint_hex());
        for (index, step) in self.steps.iter().enumerate() {
            text.push_str(&format!("  {}. {}\n", index + 1, step.action));
            text.push_str(&format!("     now: {}\n", step.precondition));
            text.push_str(&format!("     after: {}\n", step.expected));
            if step.privileged {
                text.push_str("     needs administrator permission\n");
            }
            text.push_str(&format!("     undo: {}\n", step.undo));
        }
        text.push_str(
            "Nothing is deleted. Each step is checked by reading the real state afterwards.\n",
        );
        text
    }

    /// Recompute the fingerprint from the steps, so a plan that was altered
    /// after creation is detected.
    pub(crate) fn is_intact(&self) -> bool {
        fingerprint(&self.steps) == self.fingerprint
    }
}

fn fingerprint(steps: &[Step]) -> [u8; 32] {
    let encoded = serde_json::to_vec(steps).expect("plan steps always serialize");
    let mut hasher = Sha256::new();
    hasher.update(FINGERPRINT_DOMAIN);
    hasher.update((encoded.len() as u64).to_be_bytes());
    hasher.update(&encoded);
    hasher.finalize().into()
}

pub(crate) fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The user's confirmation of one exact plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirmation {
    fingerprint: [u8; 32],
    privilege: PrivilegeConsent,
}

impl Confirmation {
    /// Create this only after the user has seen `plan.summary()` and agreed.
    pub fn for_plan(plan: &Plan) -> Self {
        Self {
            fingerprint: plan.fingerprint,
            privilege: PrivilegeConsent::NotGranted,
        }
    }

    /// For a UI that sends the confirmed fingerprint back as text.
    pub fn from_fingerprint_hex(hex: &str) -> Option<Self> {
        if hex.len() != 64 {
            return None;
        }
        let mut fingerprint = [0u8; 32];
        for (index, chunk) in hex.as_bytes().chunks(2).enumerate() {
            let text = std::str::from_utf8(chunk).ok()?;
            fingerprint[index] = u8::from_str_radix(text, 16).ok()?;
        }
        Some(Self {
            fingerprint,
            privilege: PrivilegeConsent::NotGranted,
        })
    }

    /// The user also granted administrator permission for this plan.
    pub fn with_privilege(mut self) -> Self {
        self.privilege = PrivilegeConsent::Granted;
        self
    }

    pub fn privilege(&self) -> PrivilegeConsent {
        self.privilege
    }

    pub(crate) fn matches(&self, plan: &Plan) -> bool {
        self.fingerprint == plan.fingerprint
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanError {
    Empty,
    UnknownSource(String),
    UnknownChange {
        source: String,
        change_id: u64,
    },
    AlreadyUndone {
        source: String,
        change_id: u64,
    },
    /// The key changed after the change being reverted.
    Conflict {
        source: String,
        key: String,
        expected: Value,
        actual: Value,
    },
    DuplicateSubject(String),
    NothingToDo(String),
    NoCandidate(String),
    NotSupported(String),
    Source {
        source: String,
        error: SourceError,
    },
}

impl fmt::Display for PlanError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => formatter.write_str("no recovery steps were requested"),
            Self::UnknownSource(name) => write!(formatter, "unknown recovery source: {name}"),
            Self::UnknownChange { source, change_id } => {
                write!(formatter, "{source} has no change #{change_id}")
            }
            Self::AlreadyUndone { source, change_id } => {
                write!(formatter, "{source} change #{change_id} was already undone")
            }
            Self::Conflict {
                source,
                key,
                expected,
                actual,
            } => write!(
                formatter,
                "{source} {key} changed again since that change (expected {expected}, now {actual}); revert the later change first or reset the key"
            ),
            Self::DuplicateSubject(subject) => {
                write!(formatter, "a plan may touch {subject} only once")
            }
            Self::NothingToDo(message)
            | Self::NoCandidate(message)
            | Self::NotSupported(message) => formatter.write_str(message),
            Self::Source { source, error } => write!(formatter, "{source}: {error}"),
        }
    }
}

impl Error for PlanError {}
