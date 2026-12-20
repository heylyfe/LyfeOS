use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupError {
    /// The catalogue or a component definition is invalid.
    Catalogue(String),
    UnknownComponent(String),
    UnknownFeature {
        component: String,
        feature: String,
    },
    DependencyCycle(Vec<String>),
    /// Removing `component` would break installed components that need it.
    DependencyInUse {
        component: String,
        needed_by: Vec<String>,
    },
    NotInstalled(String),
    /// A signed release or bundle file failed verification or could not be read.
    Release {
        component: String,
        message: String,
    },
    NotEnoughSpace {
        needed: u64,
        available: u64,
    },
    /// The confirmation does not match this exact plan.
    PlanNotConfirmed,
    /// The machine changed since the plan was made; plan again.
    StalePlan(String),
    /// Interrupted operations exist; run `recover` first.
    NeedsRecovery(Vec<String>),
    JournalCorrupt {
        journal: String,
        line: usize,
    },
    /// A plan step points outside the per-user install area or HKCU allow-list.
    Unsafe(String),
    Io(String),
}

impl fmt::Display for SetupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Catalogue(m) => write!(f, "invalid catalogue: {m}"),
            Self::UnknownComponent(c) => write!(f, "unknown component '{c}'"),
            Self::UnknownFeature { component, feature } => {
                write!(f, "component '{component}' has no feature '{feature}'")
            }
            Self::DependencyCycle(c) => write!(f, "dependency cycle: {}", c.join(" -> ")),
            Self::DependencyInUse {
                component,
                needed_by,
            } => write!(
                f,
                "'{component}' is still needed by: {}",
                needed_by.join(", ")
            ),
            Self::NotInstalled(c) => write!(f, "'{c}' is not installed"),
            Self::Release { component, message } => write!(f, "{component}: {message}"),
            Self::NotEnoughSpace { needed, available } => write!(
                f,
                "not enough disk space: needs {}, only {} free",
                crate::plan::human_size(*needed),
                crate::plan::human_size(*available)
            ),
            Self::PlanNotConfirmed => write!(f, "the confirmation does not match this plan"),
            Self::StalePlan(m) => write!(f, "the plan is out of date ({m}); plan again"),
            Self::NeedsRecovery(j) => write!(
                f,
                "Setup was interrupted last time ({}); it tidies up first, then you can try again",
                j.join(", ")
            ),
            Self::JournalCorrupt { journal, line } => {
                write!(f, "journal '{journal}' is corrupt at line {line}")
            }
            Self::Unsafe(m) => write!(f, "refused unsafe step: {m}"),
            Self::Io(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for SetupError {}
