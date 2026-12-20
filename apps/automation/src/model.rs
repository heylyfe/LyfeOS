use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

pub const MAX_ACTIONS: usize = 32;
pub const MAX_PARAMETERS: usize = 32;
pub const MAX_COLLECTION_ITEMS: usize = 32;
pub const MAX_PARAMETER_DEPTH: usize = 4;
pub const MAX_TEXT_LENGTH: usize = 4096;
pub const MAX_NAME_LENGTH: usize = 256;

macro_rules! string_id {
    ($name:ident) => {
        #[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
        pub struct $name(String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Self {
                Self(value.into())
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self::new(value)
            }
        }

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self::new(value)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }
    };
}

string_id!(PlanId);
string_id!(ActionId);
string_id!(TriggerId);
string_id!(ActionKind);
string_id!(CapabilityId);
string_id!(ResourceId);

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct RunId(u64);

impl RunId {
    pub(crate) fn from_raw(value: u64) -> Self {
        Self(value)
    }

    pub fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for RunId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct ApprovalId(u64);

impl ApprovalId {
    pub(crate) fn from_raw(value: u64) -> Self {
        Self(value)
    }

    pub fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for ApprovalId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Permission {
    pub capability: CapabilityId,
    pub resource: ResourceId,
}

impl Permission {
    pub fn new(capability: impl Into<CapabilityId>, resource: impl Into<ResourceId>) -> Self {
        Self {
            capability: capability.into(),
            resource: resource.into(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct UserTrigger {
    pub source: String,
    pub event: String,
}

impl UserTrigger {
    pub fn new(source: impl Into<String>, event: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            event: event.into(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum TriggerKind {
    Manual,
    UserDefined(UserTrigger),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Trigger {
    pub id: TriggerId,
    pub name: String,
    pub kind: TriggerKind,
}

impl Trigger {
    pub fn manual(id: impl Into<TriggerId>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind: TriggerKind::Manual,
        }
    }

    pub fn user_defined(
        id: impl Into<TriggerId>,
        name: impl Into<String>,
        trigger: UserTrigger,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind: TriggerKind::UserDefined(trigger),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Value {
    Bool(bool),
    Integer(i64),
    Text(String),
    List(Vec<Value>),
    Map(BTreeMap<String, Value>),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub id: ActionId,
    pub kind: ActionKind,
    pub permission: Permission,
    pub input: BTreeMap<String, Value>,
    pub reason: String,
}

impl Action {
    pub fn new(
        id: impl Into<ActionId>,
        kind: impl Into<ActionKind>,
        permission: Permission,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            kind: kind.into(),
            permission,
            input: BTreeMap::new(),
            reason: reason.into(),
        }
    }

    pub fn with_input(mut self, key: impl Into<String>, value: Value) -> Self {
        self.input.insert(key.into(), value);
        self
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub id: PlanId,
    pub name: String,
    pub trigger: Trigger,
    pub actions: Vec<Action>,
}

impl Plan {
    pub fn new(
        id: impl Into<PlanId>,
        name: impl Into<String>,
        trigger: Trigger,
        actions: Vec<Action>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            trigger,
            actions,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ActionGrant {
    action_id: ActionId,
    action_kind: ActionKind,
    permission: Permission,
}

impl ActionGrant {
    pub(crate) fn new(action: &Action) -> Self {
        Self {
            action_id: action.id.clone(),
            action_kind: action.kind.clone(),
            permission: action.permission.clone(),
        }
    }

    pub fn action_id(&self) -> &ActionId {
        &self.action_id
    }

    pub fn action_kind(&self) -> &ActionKind {
        &self.action_kind
    }

    pub fn permission(&self) -> &Permission {
        &self.permission
    }

    pub(crate) fn matches(&self, action: &Action) -> bool {
        self.action_id == action.id
            && self.action_kind == action.kind
            && self.permission == action.permission
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum IssueCode {
    InvalidPlan,
    InvalidTrigger,
    EmptyPlan,
    TooManyActions,
    InvalidAction,
    DuplicateActionId,
    EmptyReason,
    UnknownAction,
    PermissionMismatch,
    InvalidPermission,
    InvalidInput,
    EmergencyStopped,
    RunAlreadyActive,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ValidationIssue {
    pub code: IssueCode,
    pub message: String,
}

impl ValidationIssue {
    pub(crate) fn new(code: IssueCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ActionDecision {
    Allowed,
    Denied(ValidationIssue),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ActionPreview {
    pub summary: String,
    pub undo_notes: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PlannedAction {
    pub index: usize,
    pub action: Action,
    pub decision: ActionDecision,
    pub preview: Option<ActionPreview>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DryRunReport {
    pub plan_id: PlanId,
    pub trigger: Trigger,
    pub actions: Vec<PlannedAction>,
    pub issues: Vec<ValidationIssue>,
}

impl DryRunReport {
    pub fn is_executable(&self) -> bool {
        self.issues.is_empty()
            && !self.actions.is_empty()
            && self
                .actions
                .iter()
                .all(|action| action.decision == ActionDecision::Allowed)
    }

    pub fn render_text(&self) -> String {
        let mut output = format!(
            "Plan: {}\nTrigger: {} ({})\nIssues:\n",
            self.plan_id, self.trigger.name, self.trigger.id
        );
        if self.issues.is_empty() {
            output.push_str("- none\n");
        } else {
            for issue in &self.issues {
                output.push_str(&format!("- {:?}: {}\n", issue.code, issue.message));
            }
        }
        output.push_str("Actions:\n");
        if self.actions.is_empty() {
            output.push_str("- none\n");
        }
        for planned in &self.actions {
            let decision = match &planned.decision {
                ActionDecision::Allowed => "ALLOWED".to_owned(),
                ActionDecision::Denied(issue) => {
                    format!("DENIED ({:?}): {}", issue.code, issue.message)
                }
            };
            output.push_str(&format!(
                "{}. {} ({}): {}\n   Reason: {}\n   Permission: {}:{}\n",
                planned.index + 1,
                planned.action.id,
                planned.action.kind,
                decision,
                planned.action.reason,
                planned.action.permission.capability,
                planned.action.permission.resource
            ));
            if let Some(preview) = &planned.preview {
                output.push_str(&format!(
                    "   Summary: {}\n   Undo: {}\n",
                    preview.summary, preview.undo_notes
                ));
            } else {
                output.push_str(
                    "   Summary: No preview available.\n   Undo: No undo notes available.\n",
                );
            }
        }
        output
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UndoOperation {
    Copy,
    Move,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct UndoReceipt {
    pub action_id: ActionId,
    pub operation: UndoOperation,
    pub source: String,
    pub destination: String,
    pub source_sha256: String,
    pub destination_sha256: String,
    pub instructions: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct IdeaUndoReceipt {
    pub action_id: ActionId,
    pub kind: String,
    pub summary: String,
    pub instructions: String,
    pub state: BTreeMap<String, String>,
}

impl IdeaUndoReceipt {
    pub fn new(
        action_id: ActionId,
        kind: impl Into<String>,
        summary: impl Into<String>,
        instructions: impl Into<String>,
    ) -> Self {
        Self {
            action_id,
            kind: kind.into(),
            summary: summary.into(),
            instructions: instructions.into(),
            state: BTreeMap::new(),
        }
    }

    pub fn with_state(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.state.insert(key.into(), value.into());
        self
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct ActionOutput {
    pub value: Option<Value>,
    pub message: String,
    #[serde(default)]
    pub undo: Option<UndoReceipt>,
    #[serde(default)]
    pub idea_undo: Option<Box<IdeaUndoReceipt>>,
}

impl ActionOutput {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            value: None,
            message: message.into(),
            undo: None,
            idea_undo: None,
        }
    }

    pub fn with_value(value: Value) -> Self {
        Self {
            value: Some(value),
            message: String::new(),
            undo: None,
            idea_undo: None,
        }
    }

    pub fn with_undo(mut self, receipt: UndoReceipt) -> Self {
        self.undo = Some(receipt);
        self
    }

    pub fn with_idea_undo(mut self, receipt: IdeaUndoReceipt) -> Self {
        self.idea_undo = Some(Box::new(receipt));
        self
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ActionReportStatus {
    Succeeded,
    Failed,
    NotRun,
    Indeterminate,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ActionReport {
    pub action_id: ActionId,
    pub action_kind: ActionKind,
    pub status: ActionReportStatus,
    pub message: String,
    pub output: Option<ActionOutput>,
}

impl ActionReport {
    pub(crate) fn not_run(action: &Action) -> Self {
        Self {
            action_id: action.id.clone(),
            action_kind: action.kind.clone(),
            status: ActionReportStatus::NotRun,
            message: "Not run.".to_owned(),
            output: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum RunStatus {
    Running,
    Succeeded,
    Failed,
    Cancelled,
    EmergencyStopped,
    AuditFailed,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RunReport {
    pub run_id: RunId,
    pub plan_id: PlanId,
    pub status: RunStatus,
    pub actions: Vec<ActionReport>,
    pub error: Option<String>,
}

impl RunReport {
    pub(crate) fn new(run_id: RunId, plan: &Plan) -> Self {
        Self {
            run_id,
            plan_id: plan.id.clone(),
            status: RunStatus::Running,
            actions: plan.actions.iter().map(ActionReport::not_run).collect(),
            error: None,
        }
    }
}
