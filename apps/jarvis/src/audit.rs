use std::collections::VecDeque;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuditEventKind {
    Turn,
    ToolExecution,
    PermissionDenied,
    ConfirmationRequested,
    ConfirmationApproved,
    ConfirmationDenied,
    ModelFailure,
    ModelEscalation,
    MemoryChange,
    ResourceChange,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuditOutcome {
    Success,
    Failure,
    Pending,
    Denied,
    Unverified,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditEvent {
    pub sequence: u64,
    pub timestamp_unix_ms: u64,
    pub request_id: String,
    pub kind: AuditEventKind,
    pub tool: Option<String>,
    pub outcome: AuditOutcome,
    pub detail: String,
}

#[derive(Clone, Debug)]
pub struct AuditLog {
    events: VecDeque<AuditEvent>,
    capacity: usize,
    next_sequence: u64,
}

impl Default for AuditLog {
    fn default() -> Self {
        Self {
            events: VecDeque::new(),
            capacity: 256,
            next_sequence: 1,
        }
    }
}

impl AuditLog {
    pub fn record(
        &mut self,
        request_id: impl Into<String>,
        kind: AuditEventKind,
        tool: Option<String>,
        outcome: AuditOutcome,
        detail: impl Into<String>,
    ) {
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.saturating_add(1);
        let timestamp_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            .min(u64::MAX as u128) as u64;
        self.events.push_back(AuditEvent {
            sequence,
            timestamp_unix_ms,
            request_id: request_id.into(),
            kind,
            tool,
            outcome,
            detail: detail.into(),
        });
        while self.events.len() > self.capacity {
            self.events.pop_front();
        }
    }

    pub fn events(&self) -> &VecDeque<AuditEvent> {
        &self.events
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
}
