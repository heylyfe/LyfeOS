use serde::{Deserialize, Serialize};
use std::fmt;

/// A configuration value as Recovery sees it. Adapters convert their own
/// value types into this one, so the engine does not depend on any app.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Value {
    Bool(bool),
    Integer(i64),
    Text(String),
    /// Ordered list of strings, such as Settings' `StringList` values.
    TextList(Vec<String>),
}

impl fmt::Display for Value {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bool(value) => write!(formatter, "{value}"),
            Self::Integer(value) => write!(formatter, "{value}"),
            Self::Text(value) => write!(formatter, "{value:?}"),
            Self::TextList(values) => write!(formatter, "{values:?}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeKind {
    Set,
    Undo,
}

/// One entry of a component's configuration change history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigChange {
    pub id: u64,
    pub key: String,
    pub kind: ChangeKind,
    /// Value before the change, as the owning component recorded it.
    pub previous: Value,
    /// Value that was asked for.
    pub requested: Value,
    /// Value the owning component read back after the change.
    pub applied: Value,
    /// For an undo entry, the change it undid.
    pub undoes: Option<u64>,
}

/// A fresh read of one configuration key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigRead {
    pub value: Value,
    /// `Some` when the value fails the key's schema.
    pub problem: Option<String>,
}

impl ConfigRead {
    pub fn valid(value: Value) -> Self {
        Self {
            value,
            problem: None,
        }
    }

    pub fn invalid(value: Value, problem: impl Into<String>) -> Self {
        Self {
            value,
            problem: Some(problem.into()),
        }
    }
}

/// A release that has just passed full verification by its owner.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ReleaseRef {
    pub release_id: String,
    pub version: String,
}

impl fmt::Display for ReleaseRef {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let short: String = self.release_id.chars().take(12).collect();
        write!(formatter, "{} ({short})", self.version)
    }
}

/// A retained release on disk. `version` is `Some` only when its signed
/// manifest verified; `problem` explains why it did not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetainedRelease {
    pub release_id: String,
    pub version: Option<String>,
    pub problem: Option<String>,
}

impl RetainedRelease {
    pub fn signed(&self) -> Option<ReleaseRef> {
        match (&self.version, &self.problem) {
            (Some(version), None) => Some(ReleaseRef {
                release_id: self.release_id.clone(),
                version: version.clone(),
            }),
            _ => None,
        }
    }
}

/// What a fresh read showed for the subject of a step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Observation {
    Config {
        value: Value,
        valid: bool,
    },
    ActiveRelease(ReleaseRef),
    /// The active release did not pass verification. The message is kept
    /// for reports but ignored when comparing states.
    ReleaseUnverified(String),
}

impl Observation {
    pub(crate) fn from_config(read: &ConfigRead) -> Self {
        Self::Config {
            value: read.value.clone(),
            valid: read.problem.is_none(),
        }
    }

    /// State equality used for preconditions. Two unverified observations
    /// are the same state even when the error text differs.
    pub fn same_state(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::ReleaseUnverified(_), Self::ReleaseUnverified(_)) => true,
            _ => self == other,
        }
    }
}

impl fmt::Display for Observation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config { value, valid: true } => write!(formatter, "{value}"),
            Self::Config {
                value,
                valid: false,
            } => write!(formatter, "{value} (fails its schema)"),
            Self::ActiveRelease(release) => write!(formatter, "active release {release}"),
            Self::ReleaseUnverified(error) => {
                write!(formatter, "active release does not verify: {error}")
            }
        }
    }
}

/// The end state a step must reach to count as verified.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Expected {
    Config {
        source: String,
        key: String,
        value: Value,
    },
    ActiveRelease {
        application: String,
        one_of: Vec<ReleaseRef>,
    },
}

impl Expected {
    pub fn is_met_by(&self, observation: &Observation) -> bool {
        match (self, observation) {
            (Self::Config { value, .. }, Observation::Config { value: seen, valid }) => {
                *valid && seen == value
            }
            (Self::ActiveRelease { one_of, .. }, Observation::ActiveRelease(active)) => {
                one_of.iter().any(|candidate| candidate == active)
            }
            _ => false,
        }
    }
}

impl fmt::Display for Expected {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config { key, value, .. } => write!(formatter, "{key} = {value}"),
            Self::ActiveRelease {
                application,
                one_of,
            } => {
                write!(formatter, "{application} active release is ")?;
                for (index, release) in one_of.iter().enumerate() {
                    if index > 0 {
                        formatter.write_str(" or ")?;
                    }
                    write!(formatter, "{release}")?;
                }
                Ok(())
            }
        }
    }
}
