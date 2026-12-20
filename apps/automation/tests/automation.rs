use automation_core::{
    Action, ActionDecision, ActionError, ActionId, ActionKind, ActionOutput, ActionPolicy,
    ActionPreview, ActionReportStatus, ActionWorker, Approval, AuditEntry, AuditError, AuditEvent,
    AuditLog, AutomationApi, CancellationToken, Core, CoreError, DryRunReport, EmergencyStopReset,
    ExplicitConsent, IssueCode, JarvisCoreAdapter, MemoryAuditLog, Permission, Plan, PlanApprover,
    RunHandle, RunStatus, Trigger, UserTrigger, Value, WorkerLauncher,
};
use std::sync::{mpsc, Arc, Mutex};

static_assertions::assert_not_impl_any!(
    JarvisCoreAdapter: AutomationApi,
    PlanApprover,
    EmergencyStopReset
);
use std::thread;
use std::time::Duration;

#[derive(Clone, Debug)]
enum Behavior {
    Success,
    Failure(&'static str),
    Panic,
    Block(mpsc::Sender<()>),
}

struct FakePolicy {
    permission: Permission,
}

impl FakePolicy {
    fn new(permission: Permission) -> Self {
        Self { permission }
    }
}

impl ActionPolicy for FakePolicy {
    fn required_permission(&self, _action: &Action) -> Result<Permission, ActionError> {
        Ok(self.permission.clone())
    }

    fn describe(&self, action: &Action) -> Result<ActionPreview, ActionError> {
        Ok(ActionPreview {
            summary: format!("Fake action {}", action.id),
            undo_notes: "Fake actions have no side effects to undo.".to_owned(),
        })
    }
}

struct FakeLauncher {
    calls: Arc<Mutex<Vec<ActionId>>>,
    behavior: Behavior,
}

impl FakeLauncher {
    fn new(calls: Arc<Mutex<Vec<ActionId>>>, behavior: Behavior) -> Self {
        Self { calls, behavior }
    }
}

struct FakeWorker {
    action: Action,
    calls: Arc<Mutex<Vec<ActionId>>>,
    behavior: Behavior,
}

impl WorkerLauncher for FakeLauncher {
    fn launch(
        &self,
        action: Action,
        cancellation: &CancellationToken,
    ) -> Result<Box<dyn ActionWorker>, ActionError> {
        cancellation.check()?;
        Ok(Box::new(FakeWorker {
            action,
            calls: Arc::clone(&self.calls),
            behavior: self.behavior.clone(),
        }))
    }
}

impl ActionWorker for FakeWorker {
    fn wait(&mut self, cancellation: &CancellationToken) -> Result<ActionOutput, ActionError> {
        cancellation.check()?;
        self.calls
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(self.action.id.clone());
        match &self.behavior {
            Behavior::Success => Ok(ActionOutput::new("fake action completed")),
            Behavior::Failure(message) => Err(ActionError::new(*message)),
            Behavior::Panic => panic!("fake handler panic"),
            Behavior::Block(started) => {
                started
                    .send(())
                    .map_err(|error| ActionError::new(error.to_string()))?;
                while !cancellation.is_cancelled() {
                    thread::sleep(Duration::from_millis(2));
                }
                Err(ActionError::new("fake action observed cancellation"))
            }
        }
    }
}

struct Fixture {
    api: automation_core::Api,
    authority: automation_core::ApprovalAuthority,
    safety: automation_core::SafetyController,
    audit: Arc<dyn AuditLog>,
    calls: Arc<Mutex<Vec<ActionId>>>,
}

impl Fixture {
    fn new(handlers: Vec<(&str, Behavior)>) -> Self {
        Self::with_audit(Arc::new(MemoryAuditLog::default()), handlers)
    }

    fn with_audit(audit: Arc<dyn AuditLog>, handlers: Vec<(&str, Behavior)>) -> Self {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut builder = Core::builder(Arc::clone(&audit));
        for (kind, behavior) in handlers {
            builder
                .register_action(
                    ActionKind::from(kind),
                    Arc::new(FakePolicy::new(permission(kind))),
                    Arc::new(FakeLauncher::new(Arc::clone(&calls), behavior)),
                )
                .unwrap();
        }
        let core = builder.build();
        Self {
            api: core.api(),
            authority: core.approval_authority(),
            safety: core.safety_controller(),
            audit,
            calls,
        }
    }

    fn calls(&self) -> Vec<ActionId> {
        self.calls
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn entries(&self) -> Vec<AuditEntry> {
        self.audit.entries().unwrap()
    }
}

struct FailOnEventLog {
    event: AuditEvent,
    inner: MemoryAuditLog,
}

impl FailOnEventLog {
    fn new(event: AuditEvent) -> Self {
        Self {
            event,
            inner: MemoryAuditLog::default(),
        }
    }
}

impl AuditLog for FailOnEventLog {
    fn append(&self, entry: AuditEntry) -> Result<(), AuditError> {
        if entry.event == self.event {
            Err(AuditError::new("injected audit failure"))
        } else {
            self.inner.append(entry)
        }
    }

    fn entries(&self) -> Result<Vec<AuditEntry>, AuditError> {
        self.inner.entries()
    }
}

fn permission(kind: &str) -> Permission {
    Permission::new(
        automation_core::CapabilityId::from(format!("capability:{kind}")),
        automation_core::ResourceId::from(format!("resource:{kind}")),
    )
}

fn action(id: &str, kind: &str) -> Action {
    Action::new(
        ActionId::from(id),
        ActionKind::from(kind),
        permission(kind),
        format!("Reason for {id}"),
    )
}

fn plan(actions: Vec<Action>) -> Plan {
    Plan::new(
        "plan-1",
        "Test plan",
        Trigger::manual("trigger-1", "Explicit test trigger"),
        actions,
    )
}

fn approve_all(fixture: &Fixture, plan: &Plan) -> Approval {
    let action_ids: Vec<ActionId> = plan
        .actions
        .iter()
        .map(|action| action.id.clone())
        .collect();
    fixture
        .authority
        .approve(plan, &action_ids, ExplicitConsent::new("test-user"))
        .unwrap()
}

fn start_through_typed_interface(api: &dyn AutomationApi, approval: Approval) -> RunHandle {
    api.start(approval).unwrap()
}

fn dry_run_through_typed_interface(
    api: &dyn AutomationApi,
    plan: &Plan,
) -> Result<DryRunReport, CoreError> {
    api.dry_run(plan)
}

fn wait_for_start(receiver: &mpsc::Receiver<()>) {
    receiver
        .recv_timeout(Duration::from_secs(5))
        .expect("fake action did not start");
}

#[test]
fn dry_run_lists_every_action_and_reason_without_executing() {
    let fixture = Fixture::new(vec![
        ("first", Behavior::Success),
        ("second", Behavior::Success),
    ]);
    let mut first = action("action-1", "first");
    first.reason = "First explicit reason".to_owned();
    let mut second = action("action-2", "second");
    second.reason = "Second explicit reason".to_owned();
    let plan = plan(vec![first, second]);

    let report = fixture.api.dry_run(&plan).unwrap();

    assert!(report.is_executable());
    assert_eq!(report.actions.len(), 2);
    assert_eq!(report.actions[0].action.reason, "First explicit reason");
    assert_eq!(report.actions[1].action.reason, "Second explicit reason");
    assert!(report
        .actions
        .iter()
        .all(|action| action.decision == ActionDecision::Allowed));
    assert!(fixture.calls().is_empty());
    assert!(fixture
        .entries()
        .iter()
        .any(|entry| entry.event == AuditEvent::DryRun));
}

#[test]
fn dry_run_denies_unknown_actions_and_exact_permission_mismatches() {
    let fixture = Fixture::new(vec![("known", Behavior::Success)]);
    let unknown = action("action-1", "missing");
    let mut mismatched = action("action-2", "known");
    mismatched.permission = Permission::new("capability:known", "another-resource");
    let plan = plan(vec![unknown, mismatched]);

    let report = fixture.api.dry_run(&plan).unwrap();

    assert!(!report.is_executable());
    assert_eq!(report.actions.len(), 2);
    assert!(matches!(
        &report.actions[0].decision,
        ActionDecision::Denied(issue) if issue.code == IssueCode::UnknownAction
    ));
    assert!(matches!(
        &report.actions[1].decision,
        ActionDecision::Denied(issue) if issue.code == IssueCode::PermissionMismatch
    ));
    let action_ids: Vec<ActionId> = plan
        .actions
        .iter()
        .map(|action| action.id.clone())
        .collect();
    assert!(matches!(
        fixture
            .authority
            .approve(&plan, &action_ids, ExplicitConsent::new("test-user")),
        Err(CoreError::PlanRejected(_))
    ));
    assert!(fixture.calls().is_empty());
}

#[test]
fn user_defined_trigger_is_validated_as_explicit_plan_data() {
    let fixture = Fixture::new(vec![("known", Behavior::Success)]);
    let mut valid = plan(vec![action("action-1", "known")]);
    valid.trigger = Trigger::user_defined(
        "trigger-user",
        "User button",
        UserTrigger::new("settings-panel", "button-pressed"),
    );
    assert!(fixture.api.dry_run(&valid).unwrap().is_executable());

    let mut invalid = valid.clone();
    invalid.trigger =
        Trigger::user_defined("trigger-user", "Invalid button", UserTrigger::new("", ""));
    let report = fixture.api.dry_run(&invalid).unwrap();
    assert!(!report.is_executable());
    assert!(report
        .issues
        .iter()
        .any(|issue| issue.code == IssueCode::InvalidTrigger));
    assert!(fixture.calls().is_empty());
}

#[test]
fn partial_approval_cannot_start_any_action() {
    let fixture = Fixture::new(vec![
        ("first", Behavior::Success),
        ("second", Behavior::Success),
    ]);
    let plan = plan(vec![
        action("action-1", "first"),
        action("action-2", "second"),
    ]);
    let approval = fixture
        .authority
        .approve(
            &plan,
            &[ActionId::from("action-1")],
            ExplicitConsent::new("test-user"),
        )
        .unwrap();

    let error = fixture.api.start(approval).unwrap_err();

    assert!(matches!(
        error,
        CoreError::ApprovalIncomplete(actions) if actions == vec![ActionId::from("action-2")]
    ));
    assert!(fixture.calls().is_empty());
}

#[test]
fn typed_interface_executes_the_exact_approved_plan_once_in_order() {
    let fixture = Fixture::new(vec![
        ("first", Behavior::Success),
        ("second", Behavior::Success),
    ]);
    let plan = plan(vec![
        action("action-1", "first").with_input("enabled", Value::Bool(true)),
        action("action-2", "second").with_input("count", Value::Integer(2)),
    ]);
    let api: &dyn AutomationApi = &fixture.api;
    assert!(dry_run_through_typed_interface(api, &plan)
        .unwrap()
        .is_executable());
    let approval = approve_all(&fixture, &plan);

    let report = start_through_typed_interface(api, approval.clone()).wait();

    assert_eq!(report.status, RunStatus::Succeeded);
    assert_eq!(
        fixture.calls(),
        vec![ActionId::from("action-1"), ActionId::from("action-2")]
    );
    assert!(report
        .actions
        .iter()
        .all(|action| action.status == ActionReportStatus::Succeeded));
    assert!(matches!(
        fixture.api.start(approval),
        Err(CoreError::UnknownApproval)
    ));
    let entries = fixture.entries();
    assert_eq!(
        entries
            .iter()
            .filter(|entry| entry.event == AuditEvent::ActionStarted)
            .count(),
        2
    );
    assert!(entries
        .iter()
        .any(|entry| entry.event == AuditEvent::RunSucceeded));
}

#[test]
fn action_failure_stops_without_retry_or_later_actions() {
    let fixture = Fixture::new(vec![
        ("first", Behavior::Success),
        ("second", Behavior::Failure("injected failure")),
        ("third", Behavior::Success),
    ]);
    let plan = plan(vec![
        action("action-1", "first"),
        action("action-2", "second"),
        action("action-3", "third"),
    ]);
    let approval = approve_all(&fixture, &plan);

    let report = fixture.api.start(approval).unwrap().wait();

    assert_eq!(report.status, RunStatus::Failed);
    assert_eq!(
        fixture.calls(),
        vec![ActionId::from("action-1"), ActionId::from("action-2")]
    );
    assert_eq!(report.actions[0].status, ActionReportStatus::Succeeded);
    assert_eq!(report.actions[1].status, ActionReportStatus::Failed);
    assert_eq!(report.actions[2].status, ActionReportStatus::NotRun);
}

#[test]
fn handler_panic_is_contained_and_stops_the_run() {
    let fixture = Fixture::new(vec![
        ("first", Behavior::Panic),
        ("second", Behavior::Success),
    ]);
    let plan = plan(vec![
        action("action-1", "first"),
        action("action-2", "second"),
    ]);
    let approval = approve_all(&fixture, &plan);

    let report = fixture.api.start(approval).unwrap().wait();

    assert_eq!(report.status, RunStatus::Failed);
    assert_eq!(fixture.calls(), vec![ActionId::from("action-1")]);
    assert_eq!(report.actions[0].status, ActionReportStatus::Failed);
    assert_eq!(report.actions[1].status, ActionReportStatus::NotRun);
    assert!(report.error.unwrap().contains("fake handler panic"));
}

#[test]
fn audit_failure_before_dispatch_fails_closed() {
    let fixture = Fixture::with_audit(
        Arc::new(FailOnEventLog::new(AuditEvent::ActionStarted)),
        vec![("known", Behavior::Success)],
    );
    let plan = plan(vec![action("action-1", "known")]);
    let approval = approve_all(&fixture, &plan);

    let report = fixture.api.start(approval).unwrap().wait();

    assert_eq!(report.status, RunStatus::AuditFailed);
    assert!(fixture.calls().is_empty());
    assert_eq!(report.actions[0].status, ActionReportStatus::NotRun);
}

#[test]
fn audit_failure_after_dispatch_stops_later_actions() {
    let fixture = Fixture::with_audit(
        Arc::new(FailOnEventLog::new(AuditEvent::ActionSucceeded)),
        vec![("first", Behavior::Success), ("second", Behavior::Success)],
    );
    let plan = plan(vec![
        action("action-1", "first"),
        action("action-2", "second"),
    ]);
    let approval = approve_all(&fixture, &plan);

    let report = fixture.api.start(approval).unwrap().wait();

    assert_eq!(report.status, RunStatus::AuditFailed);
    assert_eq!(fixture.calls(), vec![ActionId::from("action-1")]);
    assert_eq!(report.actions[0].status, ActionReportStatus::Succeeded);
    assert_eq!(report.actions[1].status, ActionReportStatus::NotRun);
}

#[test]
fn cancellation_stops_the_active_run_and_prevents_the_next_action() {
    let (started_tx, started_rx) = mpsc::channel();
    let fixture = Fixture::new(vec![
        ("first", Behavior::Block(started_tx)),
        ("second", Behavior::Success),
    ]);
    let plan = plan(vec![
        action("action-1", "first"),
        action("action-2", "second"),
    ]);
    let approval = approve_all(&fixture, &plan);
    let run = fixture.api.start(approval).unwrap();
    wait_for_start(&started_rx);

    run.cancel().unwrap();
    let report = run.wait();

    assert_eq!(report.status, RunStatus::Cancelled);
    assert_eq!(fixture.calls(), vec![ActionId::from("action-1")]);
    assert_eq!(report.actions[0].status, ActionReportStatus::Indeterminate);
    assert_eq!(report.actions[1].status, ActionReportStatus::NotRun);
}

#[test]
fn emergency_stop_latches_invalidates_approvals_and_requires_host_reset() {
    let (started_tx, started_rx) = mpsc::channel();
    let fixture = Fixture::new(vec![
        ("first", Behavior::Block(started_tx)),
        ("second", Behavior::Success),
    ]);
    let blocking_plan = plan(vec![
        action("action-1", "first"),
        action("action-2", "second"),
    ]);
    let first_approval = approve_all(&fixture, &blocking_plan);
    let invalidated_approval = approve_all(&fixture, &blocking_plan);
    let run = fixture.api.start(first_approval).unwrap();
    wait_for_start(&started_rx);

    fixture.api.emergency_stop().unwrap();
    assert!(matches!(
        fixture.safety.reset_emergency_stop(),
        Err(CoreError::RunAlreadyActive)
    ));
    let report = run.wait();

    assert_eq!(report.status, RunStatus::EmergencyStopped);
    assert_eq!(fixture.calls(), vec![ActionId::from("action-1")]);
    assert_eq!(report.actions[0].status, ActionReportStatus::Indeterminate);
    assert_eq!(report.actions[1].status, ActionReportStatus::NotRun);
    assert!(fixture.api.emergency_stopped());
    assert!(!fixture.api.dry_run(&blocking_plan).unwrap().is_executable());
    assert!(matches!(
        approve_all_result(&fixture, &blocking_plan),
        Err(CoreError::EmergencyStopped)
    ));

    fixture.safety.reset_emergency_stop().unwrap();
    assert!(!fixture.api.emergency_stopped());
    assert!(matches!(
        fixture.api.start(invalidated_approval),
        Err(CoreError::UnknownApproval)
    ));

    let safe_plan = plan(vec![action("action-3", "second")]);
    let safe_approval = approve_all(&fixture, &safe_plan);
    assert_eq!(
        fixture.api.start(safe_approval).unwrap().wait().status,
        RunStatus::Succeeded
    );
}

fn approve_all_result(fixture: &Fixture, plan: &Plan) -> Result<Approval, CoreError> {
    let action_ids: Vec<ActionId> = plan
        .actions
        .iter()
        .map(|action| action.id.clone())
        .collect();
    fixture
        .authority
        .approve(plan, &action_ids, ExplicitConsent::new("test-user"))
}

#[test]
fn concurrent_run_is_rejected_without_consuming_its_approval() {
    let (started_tx, started_rx) = mpsc::channel();
    let fixture = Fixture::new(vec![
        ("first", Behavior::Block(started_tx)),
        ("second", Behavior::Success),
    ]);
    let blocking_plan = plan(vec![action("action-1", "first")]);
    let safe_plan = plan(vec![action("action-2", "second")]);
    let blocking_approval = approve_all(&fixture, &blocking_plan);
    let safe_approval = approve_all(&fixture, &safe_plan);
    let run = fixture.api.start(blocking_approval).unwrap();
    wait_for_start(&started_rx);

    assert!(matches!(
        fixture.api.start(safe_approval.clone()),
        Err(CoreError::RunAlreadyActive)
    ));
    run.cancel().unwrap();
    assert_eq!(run.wait().status, RunStatus::Cancelled);
    assert_eq!(
        fixture.api.start(safe_approval).unwrap().wait().status,
        RunStatus::Succeeded
    );
}

#[test]
fn invalid_reasons_duplicate_ids_and_wildcards_are_rejected() {
    let fixture = Fixture::new(vec![("known", Behavior::Success)]);
    let mut empty_reason = action("action-1", "known");
    empty_reason.reason.clear();
    let report = fixture.api.dry_run(&plan(vec![empty_reason])).unwrap();
    assert!(matches!(
        &report.actions[0].decision,
        ActionDecision::Denied(issue) if issue.code == IssueCode::EmptyReason
    ));

    let duplicate = plan(vec![
        action("duplicate", "known"),
        action("duplicate", "known"),
    ]);
    let report = fixture.api.dry_run(&duplicate).unwrap();
    assert!(matches!(
        &report.actions[1].decision,
        ActionDecision::Denied(issue) if issue.code == IssueCode::DuplicateActionId
    ));

    let mut wildcard = action("wildcard", "known");
    wildcard.permission = Permission::new("*", "resource");
    let report = fixture.api.dry_run(&plan(vec![wildcard])).unwrap();
    assert!(matches!(
        &report.actions[0].decision,
        ActionDecision::Denied(issue) if issue.code == IssueCode::InvalidPermission
    ));
    assert!(fixture.calls().is_empty());
}

#[test]
fn emergency_stop_takes_effect_even_when_its_audit_append_fails() {
    let (started_tx, started_rx) = mpsc::channel();
    let fixture = Fixture::with_audit(
        Arc::new(FailOnEventLog::new(AuditEvent::EmergencyStopped)),
        vec![("first", Behavior::Block(started_tx))],
    );
    let plan = plan(vec![action("action-1", "first")]);
    let approval = approve_all(&fixture, &plan);
    let run = fixture.api.start(approval).unwrap();
    wait_for_start(&started_rx);

    assert!(matches!(
        fixture.api.emergency_stop(),
        Err(CoreError::Audit(_))
    ));
    assert!(fixture.api.emergency_stopped());
    let report = run.wait();
    assert_eq!(report.status, RunStatus::EmergencyStopped);
    assert_eq!(fixture.calls(), vec![ActionId::from("action-1")]);
}

#[test]
fn failed_reset_audit_relatches_emergency_stop() {
    let fixture = Fixture::with_audit(
        Arc::new(FailOnEventLog::new(AuditEvent::EmergencyStopReset)),
        vec![("known", Behavior::Success)],
    );
    fixture.api.emergency_stop().unwrap();

    assert!(matches!(
        fixture.safety.reset_emergency_stop(),
        Err(CoreError::Audit(_))
    ));
    assert!(fixture.api.emergency_stopped());
}

#[test]
fn jarvis_adapter_proposes_dry_runs_without_executing() {
    let fixture = Fixture::new(vec![("known", Behavior::Success)]);
    let adapter = JarvisCoreAdapter::new(fixture.api.clone());
    let plan = plan(vec![action("action-1", "known")]);

    let report = adapter.propose_plan(&plan).unwrap();

    assert!(report.is_executable());
    assert_eq!(report.actions.len(), 1);
    assert!(fixture.calls().is_empty());
    assert!(fixture
        .entries()
        .iter()
        .any(|entry| entry.event == AuditEvent::DryRun));
    assert!(!fixture
        .entries()
        .iter()
        .any(|entry| entry.event == AuditEvent::RunStarted));
}

#[test]
fn dry_run_text_includes_reasons_permissions_previews_and_undo_notes() {
    let fixture = Fixture::new(vec![("known", Behavior::Success)]);
    let plan = plan(vec![action("action-1", "known")]);
    let report = fixture.api.dry_run(&plan).unwrap();

    let text = report.render_text();

    assert!(text.contains("Plan: plan-1"));
    assert!(text.contains("Reason for action-1"));
    assert!(text.contains("Permission: capability:known:resource:known"));
    assert!(text.contains("Summary: Fake action action-1"));
    assert!(text.contains("Undo: Fake actions have no side effects to undo."));
    assert!(text.contains("ALLOWED"));
    assert!(fixture.calls().is_empty());
}
