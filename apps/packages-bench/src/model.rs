use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Approach {
    Cli,
    Com,
    PowerShell,
    Rest,
    Index,
}

impl Approach {
    pub const ALL: [Self; 5] = [
        Self::Cli,
        Self::Com,
        Self::PowerShell,
        Self::Rest,
        Self::Index,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cli => "cli",
            Self::Com => "com",
            Self::PowerShell => "powershell",
            Self::Rest => "rest",
            Self::Index => "index",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|approach| approach.as_str() == value)
    }
}

impl fmt::Display for Approach {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Operation {
    ListInstalled,
    Search,
    Show,
    CheckUpdates,
    InstallStartup,
    UninstallStartup,
}

impl Operation {
    pub const ALL: [Self; 6] = [
        Self::ListInstalled,
        Self::Search,
        Self::Show,
        Self::CheckUpdates,
        Self::InstallStartup,
        Self::UninstallStartup,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ListInstalled => "list-installed",
            Self::Search => "search",
            Self::Show => "show",
            Self::CheckUpdates => "check-updates",
            Self::InstallStartup => "install-startup",
            Self::UninstallStartup => "uninstall-startup",
        }
    }

    pub fn is_startup_proxy(self) -> bool {
        matches!(self, Self::InstallStartup | Self::UninstallStartup)
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|operation| operation.as_str() == value)
    }
}

impl fmt::Display for Operation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Cold,
    Warm,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SampleStatus {
    Success,
    Failed,
    Unsupported,
    Skipped,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct PackageRow {
    pub id: String,
    pub name: String,
    pub current_version: String,
    pub available_version: String,
    pub source: String,
    pub publisher: String,
    pub update_available: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedOutput {
    pub rows: Vec<PackageRow>,
    pub result_hash: String,
    pub proxy: Option<String>,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Sample {
    pub approach: Approach,
    pub operation: Operation,
    pub run: usize,
    pub phase: Phase,
    pub status: SampleStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parse_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    pub bytes: u64,
    pub rows: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result_hash: Option<String>,
    pub proxy: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Sample {
    pub fn unsupported(
        approach: Approach,
        operation: Operation,
        run: usize,
        phase: Phase,
        reason: String,
    ) -> Self {
        Self {
            approach,
            operation,
            run,
            phase,
            status: SampleStatus::Unsupported,
            elapsed_ms: None,
            parse_ms: None,
            exit_code: None,
            bytes: 0,
            rows: 0,
            result_hash: None,
            proxy: operation.is_startup_proxy(),
            detail: None,
            error: Some(reason),
        }
    }

    pub fn skipped(
        approach: Approach,
        operation: Operation,
        run: usize,
        phase: Phase,
        reason: String,
    ) -> Self {
        Self {
            status: SampleStatus::Skipped,
            ..Self::unsupported(approach, operation, run, phase, reason)
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Stats {
    pub samples: u64,
    pub successes: u64,
    pub failures: u64,
    pub unsupported: u64,
    pub skipped: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub median_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub p95_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mean_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parse_median_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parse_p95_ms: Option<f64>,
    pub bytes: u64,
    pub rows: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct GroupReport {
    pub approach: Approach,
    pub operation: Operation,
    pub cold: Stats,
    pub warm: Stats,
    pub all: Stats,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parity_with_cli: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub samples: Vec<Sample>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ConfigSummary {
    pub runs: usize,
    pub query: String,
    pub package_id: String,
    pub source: String,
    pub timeout_seconds: u64,
    pub max_output_bytes: usize,
    pub approaches: Vec<Approach>,
    pub rest_configured: bool,
    pub index_configured: bool,
    pub index_approved: bool,
    pub assume_source_agreements_accepted: bool,
    pub sequential: bool,
    pub phase_definition: String,
    pub source_agreement_preflight: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Decision {
    pub operation: Operation,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected: Option<Approach>,
    pub reasons: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct BenchmarkReport {
    pub schema_version: u32,
    pub mode: String,
    pub generated_at_unix: u64,
    pub config: ConfigSummary,
    pub groups: Vec<GroupReport>,
    pub decisions: Vec<Decision>,
}
