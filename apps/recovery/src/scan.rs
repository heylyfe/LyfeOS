use crate::model::{Expected, Value};
use crate::plan::RecoveryRequest;
use std::fmt;

/// One problem found by an integrity check. `repair`, when present, is a
/// request that can be planned to fix it. No repair is offered where the
/// owning component cannot perform one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Finding {
    SourceUnavailable {
        source: String,
        error: String,
    },
    ConfigInvalid {
        source: String,
        key: String,
        value: Value,
        problem: String,
        repair: Option<RecoveryRequest>,
    },
    ConfigDrift {
        source: String,
        key: String,
        recorded: Value,
        actual: Value,
        repair: Option<RecoveryRequest>,
    },
    /// The history shows a change whose read-back differed from the request.
    ConfigChangeNotApplied {
        source: String,
        change_id: u64,
        key: String,
        requested: Value,
        applied: Value,
    },
    ReleaseUnverified {
        application: String,
        error: String,
        repair: Option<RecoveryRequest>,
    },
    RetainedReleaseInvalid {
        application: String,
        release_id: String,
        problem: String,
    },
    InterruptedStep {
        plan: String,
        step: usize,
        action: String,
        expected: Expected,
    },
    JournalCorrupt {
        line: usize,
        error: String,
    },
    JournalUnreadable {
        error: String,
    },
}

impl Finding {
    pub fn repair(&self) -> Option<&RecoveryRequest> {
        match self {
            Self::ConfigInvalid { repair, .. }
            | Self::ConfigDrift { repair, .. }
            | Self::ReleaseUnverified { repair, .. } => repair.as_ref(),
            _ => None,
        }
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SourceUnavailable { source, error } => {
                write!(formatter, "{source} could not be checked: {error}")
            }
            Self::ConfigInvalid {
                source,
                key,
                value,
                problem,
                repair,
            } => {
                write!(formatter, "{source} {key} is {value}, which is invalid: {problem}")?;
                if repair.is_none() {
                    formatter.write_str(" (no automatic repair is available for this source)")?;
                }
                Ok(())
            }
            Self::ConfigDrift {
                source,
                key,
                recorded,
                actual,
                ..
            } => write!(
                formatter,
                "{source} {key} is {actual} but {source} last recorded {recorded}"
            ),
            Self::ConfigChangeNotApplied {
                source,
                change_id,
                key,
                requested,
                applied,
            } => write!(
                formatter,
                "{source} change #{change_id} asked for {key} = {requested} but the system kept {applied}"
            ),
            Self::ReleaseUnverified {
                application,
                error,
                repair,
            } => {
                write!(formatter, "{application} active release does not verify: {error}")?;
                if repair.is_none() {
                    formatter.write_str(" (no retained signed release to repair from)")?;
                }
                Ok(())
            }
            Self::RetainedReleaseInvalid {
                application,
                release_id,
                problem,
            } => {
                let short: String = release_id.chars().take(12).collect();
                write!(
                    formatter,
                    "{application} retained release {short} is not usable: {problem}"
                )
            }
            Self::InterruptedStep {
                plan, step, action, ..
            } => {
                let short: String = plan.chars().take(12).collect();
                write!(
                    formatter,
                    "recovery plan {short} stopped during step {} ({action}); its result was never checked",
                    step + 1
                )
            }
            Self::JournalCorrupt { line, error } => {
                write!(formatter, "recovery journal line {line} is unreadable: {error}")
            }
            Self::JournalUnreadable { error } => {
                write!(formatter, "recovery journal cannot be read: {error}")
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HealthReport {
    pub findings: Vec<Finding>,
    pub settings_checked: usize,
    pub releases_checked: usize,
}

impl HealthReport {
    pub fn is_healthy(&self) -> bool {
        self.findings.is_empty()
    }
}
