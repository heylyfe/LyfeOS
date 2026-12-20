use crate::model::{Expected, Observation};
use std::fmt;

/// What a fresh read showed after a step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepOutcome {
    /// The fresh read matches the expected state. A source error, if any,
    /// is kept: the change happened even though the source complained.
    Verified {
        observed: Observation,
        source_error: Option<String>,
    },
    /// The source refused or failed, and a fresh read shows the state is
    /// exactly as before. Safe failure.
    Unchanged {
        observed: Observation,
        source_error: String,
    },
    /// The fresh read matches neither the expected nor the original state,
    /// or the source claimed success but nothing changed.
    NotVerified {
        observed: Observation,
        source_error: Option<String>,
        note: String,
    },
    /// The fresh read failed, so the real state is unknown.
    StateUnknown {
        read_error: String,
        source_error: Option<String>,
    },
    NotAttempted,
}

impl StepOutcome {
    pub fn is_verified(&self) -> bool {
        matches!(self, Self::Verified { .. })
    }

    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::Verified { .. } => "verified",
            Self::Unchanged { .. } => "unchanged",
            Self::NotVerified { .. } => "not_verified",
            Self::StateUnknown { .. } => "state_unknown",
            Self::NotAttempted => "not_attempted",
        }
    }

    pub(crate) fn observed(&self) -> Option<&Observation> {
        match self {
            Self::Verified { observed, .. }
            | Self::Unchanged { observed, .. }
            | Self::NotVerified { observed, .. } => Some(observed),
            Self::StateUnknown { .. } | Self::NotAttempted => None,
        }
    }
}

impl fmt::Display for StepOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Verified {
                observed,
                source_error,
            } => {
                write!(formatter, "VERIFIED, now {observed}")?;
                if let Some(error) = source_error {
                    write!(formatter, " (the source also reported: {error})")?;
                }
                Ok(())
            }
            Self::Unchanged {
                observed,
                source_error,
            } => write!(
                formatter,
                "FAILED SAFELY, nothing changed ({source_error}); still {observed}"
            ),
            Self::NotVerified {
                observed,
                source_error,
                note,
            } => {
                write!(formatter, "NOT VERIFIED, {note}; observed {observed}")?;
                if let Some(error) = source_error {
                    write!(formatter, " (source error: {error})")?;
                }
                Ok(())
            }
            Self::StateUnknown {
                read_error,
                source_error,
            } => {
                write!(
                    formatter,
                    "STATE UNKNOWN, could not re-read the result: {read_error}"
                )?;
                if let Some(error) = source_error {
                    write!(formatter, " (source error: {error})")?;
                }
                Ok(())
            }
            Self::NotAttempted => formatter.write_str("not attempted"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepReport {
    pub description: String,
    pub expected: Expected,
    pub outcome: StepOutcome,
    /// Individual attempts inside the step, for example each repair candidate.
    pub attempts: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunStatus {
    /// Every step verified.
    Verified,
    /// Some steps verified, then one did not.
    Partial,
    /// No step verified.
    Failed,
    /// A re-read failed; the real state is unknown.
    StateUnknown,
    /// Nothing was attempted.
    Refused,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    ConfirmationMismatch,
    PlanAltered,
    PrivilegeNotGranted,
    UnknownSource(String),
    StalePlan {
        step: usize,
        planned: Observation,
        now: Result<Observation, String>,
    },
    JournalUnavailable(String),
}

impl fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ConfirmationMismatch => {
                formatter.write_str("the confirmation was given for a different plan")
            }
            Self::PlanAltered => formatter.write_str("the plan was altered after it was created"),
            Self::PrivilegeNotGranted => formatter
                .write_str("the plan needs administrator permission, which was not granted"),
            Self::UnknownSource(name) => write!(formatter, "unknown recovery source: {name}"),
            Self::StalePlan { step, planned, now } => {
                write!(
                    formatter,
                    "the state changed since the plan was made (step {}: planned with {planned}, now ",
                    step + 1
                )?;
                match now {
                    Ok(observation) => write!(formatter, "{observation})")?,
                    Err(error) => write!(formatter, "unreadable: {error})")?,
                }
                formatter.write_str("; make a new plan")
            }
            Self::JournalUnavailable(error) => {
                write!(formatter, "the recovery journal cannot be written: {error}")
            }
        }
    }
}

/// The honest result of executing one plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveryReport {
    pub plan: String,
    pub status: RunStatus,
    pub refusal: Option<Refusal>,
    pub steps: Vec<StepReport>,
    pub journal_errors: Vec<String>,
}

impl RecoveryReport {
    pub fn is_verified(&self) -> bool {
        self.status == RunStatus::Verified
    }
}

impl fmt::Display for RecoveryReport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let status = match self.status {
            RunStatus::Verified => "VERIFIED",
            RunStatus::Partial => "PARTIAL",
            RunStatus::Failed => "FAILED",
            RunStatus::StateUnknown => "STATE UNKNOWN",
            RunStatus::Refused => "REFUSED, nothing was changed",
        };
        let short: String = self.plan.chars().take(12).collect();
        writeln!(formatter, "Recovery plan {short}: {status}")?;
        if let Some(refusal) = &self.refusal {
            writeln!(formatter, "  Reason: {refusal}")?;
        }
        for (index, step) in self.steps.iter().enumerate() {
            writeln!(
                formatter,
                "  {}. {}: {}",
                index + 1,
                step.description,
                step.outcome
            )?;
            for attempt in &step.attempts {
                writeln!(formatter, "     - {attempt}")?;
            }
        }
        for error in &self.journal_errors {
            writeln!(formatter, "  Journal problem: {error}")?;
        }
        formatter.write_str("Nothing was deleted.")?;
        if self.steps.iter().any(|step| step.outcome.is_verified()) {
            formatter.write_str(" Verified steps can be undone with a new recovery plan.")?;
        }
        Ok(())
    }
}

/// Read-only check of a step the journal shows was interrupted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InterruptedCheck {
    pub plan: String,
    pub step: usize,
    pub action: String,
    pub expected: Expected,
    /// `Ok(true)` when the fresh read matches the expected state.
    pub took_effect: Result<bool, String>,
    pub observed: Option<Observation>,
}
