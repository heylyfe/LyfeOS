//! Sandbox core for LyfeOS (P3).
//!
//! Policy model, launch planning, agent-tool rules, hash-chained audit log
//! and the emergency stop, behind a launcher trait. Works on every Windows
//! edition; nothing here needs Windows Pro. See `docs/sandbox/`.
//!
//! What is implemented for real on Windows today is only the Job Object part
//! (`windows::JobLauncher`, current user, no administrator rights). Separate
//! accounts, window stations, firewall rules and ACL grants are planned data
//! in `plan.rs`, not yet applied by any backend.

pub mod app;
pub mod audit;
pub mod fake;
pub mod files;
pub mod launcher;
pub mod netallow;
pub mod plan;
pub mod policy;
pub mod session;
pub mod tools;

#[cfg(windows)]
pub mod window;
#[cfg(windows)]
pub mod windows;

pub use audit::{AuditEvent, AuditRecord, AuditSink, FileSink, MemorySink};
pub use fake::{FakeClock, FakeLauncher};
pub use launcher::{
    Clock, LaunchError, LaunchRequest, SandboxLauncher, SystemClock, TeardownReport,
};
pub use plan::{plan, BrokerPorts, LaunchPlan};
pub use policy::{
    Caps, FsAccess, FsGrant, GpuChoice, NetworkPolicy, PolicyViolation, Profile, ProfileKind,
};
pub use session::{Decision, GrantRequest, SessionError, SessionManager, StopReport};
