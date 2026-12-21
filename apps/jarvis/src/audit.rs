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
    FullAccessChange,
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

    pub fn recent_actions(&self, limit: usize) -> Vec<String> {
        self.events
            .iter()
            .rev()
            .filter(|event| event.outcome != AuditOutcome::Pending)
            .filter_map(|event| {
                let outcome = action_outcome(event.outcome);
                match event.kind {
                    AuditEventKind::ToolExecution => {
                        let tool = event
                            .tool
                            .as_deref()
                            .unwrap_or("unknown tool")
                            .replace('_', " ");
                        Some(format!("{tool} {outcome}."))
                    }
                    AuditEventKind::PermissionDenied => {
                        Some("An action was denied by safety policy.".to_string())
                    }
                    AuditEventKind::ConfirmationDenied => Some(
                        "You declined the requested action; nothing was changed.".to_string(),
                    ),
                    AuditEventKind::MemoryChange => {
                        Some(format!("Persistent memory update {outcome}."))
                    }
                    AuditEventKind::ResourceChange => Some(format!(
                        "Resource and model residency update {outcome}."
                    )),
                    AuditEventKind::ModelEscalation => {
                        Some(format!("Specialist model handoff {outcome}."))
                    }
                    AuditEventKind::FullAccessChange => {
                        Some(format!("Full Access {}: {outcome}.", event.detail))
                    }
                    AuditEventKind::Turn
                    | AuditEventKind::ConfirmationRequested
                    | AuditEventKind::ConfirmationApproved
                    | AuditEventKind::ModelFailure => None,
                }
            })
            .take(limit)
            .collect()
    }
}

fn action_outcome(outcome: AuditOutcome) -> &'static str {
    match outcome {
        AuditOutcome::Success => "completed",
        AuditOutcome::Unverified => "completed without verification",
        AuditOutcome::Failure => "failed",
        AuditOutcome::Denied => "was denied",
        AuditOutcome::Pending => "is still pending",
    }
}
