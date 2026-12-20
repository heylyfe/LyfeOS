//! The launcher trait: the only part that touches the operating system.
//!
//! `fake::FakeLauncher` implements it for tests on any OS. The Windows
//! backend (`windows::JobLauncher`) implements the Job Object part with the
//! current user's account and needs no administrator rights. Separate
//! accounts, window stations, firewall rules and ACL changes need the broker
//! service and an owner-approved, reversible setup step; they are planned
//! (`plan.rs`) but not implemented yet.

use crate::plan::{JobPlan, LaunchPlan};
use std::fmt;

/// One program to start inside a session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchRequest {
    pub program: String,
    pub args: Vec<String>,
    pub working_dir: Option<String>,
}

/// What `teardown` undid.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TeardownReport {
    pub acl_grants_removed: u32,
    pub firewall_rules_removed: u32,
    pub account_deleted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchError {
    pub operation: &'static str,
    pub os_code: Option<i32>,
    pub message: String,
}

impl LaunchError {
    pub fn new(operation: &'static str, message: impl Into<String>) -> Self {
        Self {
            operation,
            os_code: None,
            message: message.into(),
        }
    }
    pub fn os(operation: &'static str, code: i32, message: impl Into<String>) -> Self {
        Self {
            operation,
            os_code: Some(code),
            message: message.into(),
        }
    }
}

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.os_code {
            Some(c) => write!(
                f,
                "{} failed (OS error {c}): {}",
                self.operation, self.message
            ),
            None => write!(f, "{} failed: {}", self.operation, self.message),
        }
    }
}

impl std::error::Error for LaunchError {}

/// Operating-system side of a sandbox session.
pub trait SandboxLauncher {
    /// Create the job, account, station, firewall rules and ACL grants.
    fn prepare(&mut self, plan: &LaunchPlan) -> Result<(), LaunchError>;
    /// Start a process inside the session. Returns its PID.
    fn spawn(&mut self, session: &str, request: &LaunchRequest) -> Result<u32, LaunchError>;
    /// Apply new caps to a running session (gaming mode, owner change).
    fn update_caps(&mut self, session: &str, job: &JobPlan) -> Result<(), LaunchError>;
    /// PIDs currently in the session's job.
    fn processes(&self, session: &str) -> Result<Vec<u32>, LaunchError>;
    /// Ask processes to exit (console control event). Must not block.
    fn soft_stop(&mut self, session: &str) -> Result<(), LaunchError>;
    /// Terminate every process in the job at once.
    fn hard_stop(&mut self, session: &str) -> Result<(), LaunchError>;
    /// Terminate anything still running as the session account but outside
    /// the job (for example started by Task Scheduler). Returns the count.
    fn sweep(&mut self, session: &str) -> Result<u32, LaunchError>;
    /// Undo `prepare`: remove grants and rules, delete a throwaway account.
    fn teardown(&mut self, session: &str) -> Result<TeardownReport, LaunchError>;
}

/// Time source, so stop timing is testable.
pub trait Clock {
    fn now_ms(&self) -> u64;
    fn sleep_ms(&self, ms: u64);
}

/// Wall clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }
    fn sleep_ms(&self, ms: u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}
