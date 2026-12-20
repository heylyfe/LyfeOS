#![forbid(unsafe_code)]

mod audit;
mod engine;
mod handler;
mod model;

pub use audit::{AuditEntry, AuditError, AuditEvent, AuditLog, MemoryAuditLog};
pub use engine::{
    Api, Approval, ApprovalAuthority, AutomationApi, Core, CoreBuilder, CoreError, ExplicitConsent,
    RunHandle, SafetyController,
};
pub use handler::{ActionContext, ActionError, ActionHandler, CancellationToken};
pub use model::*;
