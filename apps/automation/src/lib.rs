#![deny(unsafe_op_in_unsafe_fn)]

mod audit;
pub mod builtin;
mod engine;
mod jarvis;
mod model;
#[cfg(feature = "network-trigger")]
mod network_trigger;
mod process;
pub mod protocol;
mod recipe;
mod worker;
mod worker_runtime;

pub use audit::{AuditEntry, AuditError, AuditEvent, AuditLog, MemoryAuditLog};
pub use builtin::{
    verify_undo, BuiltinPolicy, UndoVerification, BUILTIN_ACTION_KINDS, COPY_ACTION_KIND,
    MOVE_ACTION_KIND, OPEN_ACTION_KIND,
};
pub use engine::{
    Api, Approval, ApprovalAuthority, AutomationApi, Core, CoreBuilder, CoreError,
    EmergencyStopReset, ExplicitConsent, PlanApprover, RunHandle, SafetyController,
};
pub use jarvis::{JarvisCoreAdapter, JarvisPlanner};
pub use model::*;
#[cfg(feature = "network-trigger")]
pub use network_trigger::{
    NetworkHealthTrigger, NetworkTriggerEvent, NetworkTriggerOn, NetworkTriggerSource,
    NETWORK_TRIGGER_SOURCE,
};
pub use process::ProcessWorkerLauncher;
pub use recipe::{Recipe, RecipeError, MAX_RECIPE_BYTES, RECIPE_FORMAT, RECIPE_VERSION};
pub use worker::{ActionError, ActionPolicy, ActionWorker, CancellationToken, WorkerLauncher};
pub use worker_runtime::run_builtin_worker;
