use crate::{ActionId, Permission, PlanId, RunId};
use std::fmt;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuditEvent {
    DryRun,
    PlanApproved,
    RunStarted,
    ActionStarted,
    ActionSucceeded,
    ActionFailed,
    ActionIndeterminate,
    RunSucceeded,
    RunFailed,
    RunCancelled,
    EmergencyStopped,
    CancellationRequested,
    EmergencyStopReset,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuditEntry {
    pub sequence: u64,
    pub timestamp_unix_ms: u128,
    pub event: AuditEvent,
    pub run_id: Option<RunId>,
    pub plan_id: Option<PlanId>,
    pub action_id: Option<ActionId>,
    pub permission: Option<Permission>,
    pub detail: String,
}

impl AuditEntry {
    pub(crate) fn new(sequence: u64, event: AuditEvent) -> Self {
        let timestamp_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        Self {
            sequence,
            timestamp_unix_ms,
            event,
            run_id: None,
            plan_id: None,
            action_id: None,
            permission: None,
            detail: String::new(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuditError {
    message: String,
}

impl AuditError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for AuditError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for AuditError {}

pub trait AuditLog: Send + Sync {
    fn append(&self, entry: AuditEntry) -> Result<(), AuditError>;
    fn entries(&self) -> Result<Vec<AuditEntry>, AuditError>;
}

#[derive(Debug)]
pub struct MemoryAuditLog {
    capacity: usize,
    entries: Mutex<Vec<AuditEntry>>,
}

impl MemoryAuditLog {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            entries: Mutex::new(Vec::new()),
        }
    }

    pub fn len(&self) -> usize {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Default for MemoryAuditLog {
    fn default() -> Self {
        Self::new(1024)
    }
}

impl AuditLog for MemoryAuditLog {
    fn append(&self, entry: AuditEntry) -> Result<(), AuditError> {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if entries.len() >= self.capacity {
            return Err(AuditError::new("Audit log capacity reached"));
        }
        entries.push(entry);
        Ok(())
    }

    fn entries(&self) -> Result<Vec<AuditEntry>, AuditError> {
        Ok(self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone())
    }
}
