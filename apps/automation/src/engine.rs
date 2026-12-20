use crate::audit::{AuditEntry, AuditError, AuditEvent, AuditLog};
use crate::model::{
    Action, ActionDecision, ActionGrant, ActionId, ActionKind, ActionReportStatus, ApprovalId,
    DryRunReport, IssueCode, Permission, Plan, PlanId, PlannedAction, RunId, RunReport, RunStatus,
    TriggerKind, ValidationIssue, Value, MAX_ACTIONS, MAX_COLLECTION_ITEMS, MAX_NAME_LENGTH,
    MAX_PARAMETERS, MAX_PARAMETER_DEPTH, MAX_TEXT_LENGTH,
};
use crate::worker::{ActionPolicy, CancellationToken, WorkerLauncher};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};

const MAX_AUDIT_DETAIL_LENGTH: usize = 1024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CoreError {
    InvalidRegistration(String),
    DuplicateHandler(ActionKind),
    EmergencyStopped,
    RunAlreadyActive,
    UnknownApproval,
    InvalidApproval(String),
    PlanRejected(Vec<ValidationIssue>),
    ApprovalIncomplete(Vec<ActionId>),
    UnknownRun(RunId),
    Audit(String),
    WorkerStart(String),
}

impl fmt::Display for CoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRegistration(message) => {
                write!(formatter, "Invalid action registration: {message}")
            }
            Self::DuplicateHandler(kind) => {
                write!(formatter, "Action kind already registered: {kind}")
            }
            Self::EmergencyStopped => formatter.write_str("Emergency stop is latched"),
            Self::RunAlreadyActive => formatter.write_str("Another automation run is active"),
            Self::UnknownApproval => formatter.write_str("Approval is unknown or already used"),
            Self::InvalidApproval(message) => write!(formatter, "Invalid approval: {message}"),
            Self::PlanRejected(issues) => write!(formatter, "Plan rejected: {issues:?}"),
            Self::ApprovalIncomplete(actions) => {
                write!(formatter, "Actions lack approval: {actions:?}")
            }
            Self::UnknownRun(run_id) => write!(formatter, "Active run not found: {run_id}"),
            Self::Audit(message) => write!(formatter, "Audit failure: {message}"),
            Self::WorkerStart(message) => {
                write!(formatter, "Could not start run worker: {message}")
            }
        }
    }
}

impl std::error::Error for CoreError {}

impl From<AuditError> for CoreError {
    fn from(error: AuditError) -> Self {
        Self::Audit(error.to_string())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Approval {
    id: ApprovalId,
    plan_id: PlanId,
}

impl Approval {
    pub fn id(&self) -> ApprovalId {
        self.id
    }

    pub fn plan_id(&self) -> &PlanId {
        &self.plan_id
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExplicitConsent {
    user: String,
}

impl ExplicitConsent {
    pub fn new(user: impl Into<String>) -> Self {
        Self { user: user.into() }
    }

    pub fn user(&self) -> &str {
        &self.user
    }
}

struct Registration {
    policy: Arc<dyn ActionPolicy>,
    launcher: Arc<dyn WorkerLauncher>,
}

#[derive(Clone)]
struct ApprovedPlan {
    plan: Plan,
    grants: Vec<ActionGrant>,
}

struct ActiveRun {
    run_id: RunId,
    plan_id: PlanId,
    cancellation: CancellationToken,
}

#[derive(Default)]
struct State {
    next_run_id: u64,
    next_approval_id: u64,
    approvals: BTreeMap<u64, ApprovedPlan>,
    active: Option<ActiveRun>,
    emergency_stopped: bool,
}

struct Inner {
    registry: BTreeMap<ActionKind, Registration>,
    audit: Arc<dyn AuditLog>,
    state: Mutex<State>,
    next_audit_sequence: AtomicU64,
}

pub struct CoreBuilder {
    audit: Arc<dyn AuditLog>,
    registry: BTreeMap<ActionKind, Registration>,
}

impl CoreBuilder {
    pub fn register_action(
        &mut self,
        kind: ActionKind,
        policy: Arc<dyn ActionPolicy>,
        launcher: Arc<dyn WorkerLauncher>,
    ) -> Result<(), CoreError> {
        validate_identifier(kind.as_str(), "action kind")
            .map_err(|issue| CoreError::InvalidRegistration(issue.message))?;
        if self.registry.contains_key(&kind) {
            return Err(CoreError::DuplicateHandler(kind));
        }
        self.registry
            .insert(kind, Registration { policy, launcher });
        Ok(())
    }

    pub fn build(self) -> Core {
        Core {
            inner: Arc::new(Inner {
                registry: self.registry,
                audit: self.audit,
                state: Mutex::new(State {
                    next_run_id: 1,
                    next_approval_id: 1,
                    ..State::default()
                }),
                next_audit_sequence: AtomicU64::new(1),
            }),
        }
    }
}

#[derive(Clone)]
pub struct Core {
    inner: Arc<Inner>,
}

impl Core {
    pub fn builder(audit: Arc<dyn AuditLog>) -> CoreBuilder {
        CoreBuilder {
            audit,
            registry: BTreeMap::new(),
        }
    }

    pub fn api(&self) -> Api {
        Api {
            inner: Arc::clone(&self.inner),
        }
    }

    pub fn approval_authority(&self) -> ApprovalAuthority {
        ApprovalAuthority {
            inner: Arc::clone(&self.inner),
        }
    }

    pub fn safety_controller(&self) -> SafetyController {
        SafetyController {
            inner: Arc::clone(&self.inner),
        }
    }

    pub fn audit_entries(&self) -> Result<Vec<AuditEntry>, CoreError> {
        Ok(self.inner.audit.entries()?)
    }
}

#[derive(Clone)]
pub struct Api {
    inner: Arc<Inner>,
}

pub trait AutomationApi: Send + Sync {
    fn dry_run(&self, plan: &Plan) -> Result<DryRunReport, CoreError>;
    fn start(&self, approval: Approval) -> Result<RunHandle, CoreError>;
    fn cancel(&self, run_id: RunId) -> Result<(), CoreError>;
    fn emergency_stop(&self) -> Result<(), CoreError>;
    fn emergency_stopped(&self) -> bool;
}

impl Api {
    pub fn dry_run(&self, plan: &Plan) -> Result<DryRunReport, CoreError> {
        <Self as AutomationApi>::dry_run(self, plan)
    }

    pub fn start(&self, approval: Approval) -> Result<RunHandle, CoreError> {
        <Self as AutomationApi>::start(self, approval)
    }

    pub fn cancel(&self, run_id: RunId) -> Result<(), CoreError> {
        <Self as AutomationApi>::cancel(self, run_id)
    }

    pub fn emergency_stop(&self) -> Result<(), CoreError> {
        <Self as AutomationApi>::emergency_stop(self)
    }

    pub fn emergency_stopped(&self) -> bool {
        <Self as AutomationApi>::emergency_stopped(self)
    }
}

impl AutomationApi for Api {
    fn dry_run(&self, plan: &Plan) -> Result<DryRunReport, CoreError> {
        let state = lock_unpoisoned(&self.inner.state);
        let report = evaluate(&self.inner, plan, &state);
        drop(state);
        append_audit(
            &self.inner,
            AuditEvent::DryRun,
            None,
            Some(&plan.id),
            None,
            format!(
                "{} actions; executable={}",
                plan.actions.len(),
                report.is_executable()
            ),
        )?;
        Ok(report)
    }

    fn start(&self, approval: Approval) -> Result<RunHandle, CoreError> {
        start_run(&self.inner, approval)
    }

    fn cancel(&self, run_id: RunId) -> Result<(), CoreError> {
        cancel_run(&self.inner, run_id)
    }

    fn emergency_stop(&self) -> Result<(), CoreError> {
        emergency_stop(&self.inner)
    }

    fn emergency_stopped(&self) -> bool {
        lock_unpoisoned(&self.inner.state).emergency_stopped
    }
}

#[derive(Clone)]
pub struct ApprovalAuthority {
    inner: Arc<Inner>,
}

impl ApprovalAuthority {
    pub fn approve(
        &self,
        plan: &Plan,
        action_ids: &[ActionId],
        consent: ExplicitConsent,
    ) -> Result<Approval, CoreError> {
        validate_identifier(consent.user(), "consenting user")
            .map_err(|issue| CoreError::InvalidApproval(issue.message))?;
        if action_ids.is_empty() {
            return Err(CoreError::InvalidApproval(
                "At least one action must be approved".to_owned(),
            ));
        }

        let approval = {
            let mut state = lock_unpoisoned(&self.inner.state);
            if state.emergency_stopped {
                return Err(CoreError::EmergencyStopped);
            }
            if state.active.is_some() {
                return Err(CoreError::RunAlreadyActive);
            }
            let report = evaluate(&self.inner, plan, &state);
            if !report.issues.is_empty() {
                return Err(CoreError::PlanRejected(report.issues));
            }

            let mut seen = BTreeSet::new();
            let mut grants = Vec::with_capacity(action_ids.len());
            for action_id in action_ids {
                if !seen.insert(action_id.clone()) {
                    return Err(CoreError::InvalidApproval(format!(
                        "Duplicate action approval: {action_id}"
                    )));
                }
                let planned = report
                    .actions
                    .iter()
                    .find(|planned| &planned.action.id == action_id)
                    .ok_or_else(|| {
                        CoreError::InvalidApproval(format!("Unknown action: {action_id}"))
                    })?;
                match &planned.decision {
                    ActionDecision::Allowed => grants.push(ActionGrant::new(&planned.action)),
                    ActionDecision::Denied(issue) => {
                        return Err(CoreError::PlanRejected(vec![issue.clone()]));
                    }
                }
            }

            let id = ApprovalId::from_raw(state.next_approval_id);
            state.next_approval_id += 1;
            let approval = Approval {
                id,
                plan_id: plan.id.clone(),
            };
            state.approvals.insert(
                id.get(),
                ApprovedPlan {
                    plan: plan.clone(),
                    grants,
                },
            );
            approval
        };

        if let Err(error) = append_audit(
            &self.inner,
            AuditEvent::PlanApproved,
            None,
            Some(&plan.id),
            None,
            format!(
                "Approval {} for {} action(s) by {}",
                approval.id,
                action_ids.len(),
                consent.user()
            ),
        ) {
            lock_unpoisoned(&self.inner.state)
                .approvals
                .remove(&approval.id.get());
            return Err(error);
        }
        Ok(approval)
    }
}

pub trait PlanApprover: Send + Sync {
    fn approve(
        &self,
        plan: &Plan,
        action_ids: &[ActionId],
        consent: ExplicitConsent,
    ) -> Result<Approval, CoreError>;
}

impl PlanApprover for ApprovalAuthority {
    fn approve(
        &self,
        plan: &Plan,
        action_ids: &[ActionId],
        consent: ExplicitConsent,
    ) -> Result<Approval, CoreError> {
        ApprovalAuthority::approve(self, plan, action_ids, consent)
    }
}

#[derive(Clone)]
pub struct SafetyController {
    inner: Arc<Inner>,
}

impl SafetyController {
    pub fn emergency_stop(&self) -> Result<(), CoreError> {
        emergency_stop(&self.inner)
    }

    pub fn emergency_stopped(&self) -> bool {
        lock_unpoisoned(&self.inner.state).emergency_stopped
    }

    pub fn reset_emergency_stop(&self) -> Result<(), CoreError> {
        {
            let mut state = lock_unpoisoned(&self.inner.state);
            if state.active.is_some() {
                return Err(CoreError::RunAlreadyActive);
            }
            if !state.emergency_stopped {
                return Ok(());
            }
            state.emergency_stopped = false;
        }

        if let Err(error) = append_audit(
            &self.inner,
            AuditEvent::EmergencyStopReset,
            None,
            None,
            None,
            "Emergency stop reset by host safety controller",
        ) {
            let mut state = lock_unpoisoned(&self.inner.state);
            state.emergency_stopped = true;
            state.approvals.clear();
            if let Some(active) = &state.active {
                active.cancellation.cancel();
            }
            return Err(error);
        }
        Ok(())
    }
}

pub trait EmergencyStopReset: Send + Sync {
    fn reset_emergency_stop(&self) -> Result<(), CoreError>;
}

impl EmergencyStopReset for SafetyController {
    fn reset_emergency_stop(&self) -> Result<(), CoreError> {
        SafetyController::reset_emergency_stop(self)
    }
}

pub struct RunHandle {
    run_id: RunId,
    plan_id: PlanId,
    api: Api,
    receiver: mpsc::Receiver<RunReport>,
    worker: JoinHandle<()>,
}

impl RunHandle {
    pub fn id(&self) -> RunId {
        self.run_id
    }

    pub fn plan_id(&self) -> &PlanId {
        &self.plan_id
    }

    pub fn cancel(&self) -> Result<(), CoreError> {
        self.api.cancel(self.run_id)
    }

    pub fn wait(self) -> RunReport {
        let Self {
            run_id,
            plan_id,
            receiver,
            worker,
            ..
        } = self;
        let received = receiver.recv();
        let joined = worker.join();
        match (received, joined) {
            (Ok(report), Ok(())) => report,
            (Ok(report), Err(_)) => RunReport {
                status: RunStatus::Failed,
                error: Some("Run worker panicked after reporting".to_owned()),
                ..report
            },
            (Err(_), Ok(())) => RunReport {
                run_id,
                plan_id,
                status: RunStatus::Failed,
                actions: Vec::new(),
                error: Some("Run worker exited without a report".to_owned()),
            },
            (Err(_), Err(_)) => RunReport {
                run_id,
                plan_id,
                status: RunStatus::Failed,
                actions: Vec::new(),
                error: Some("Run worker panicked without a report".to_owned()),
            },
        }
    }
}

impl fmt::Debug for RunHandle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RunHandle")
            .field("run_id", &self.run_id)
            .field("plan_id", &self.plan_id)
            .finish_non_exhaustive()
    }
}

struct ActiveRunGuard {
    inner: Arc<Inner>,
    run_id: RunId,
}

impl Drop for ActiveRunGuard {
    fn drop(&mut self) {
        clear_active(&self.inner, self.run_id);
    }
}

fn start_run(inner: &Arc<Inner>, approval: Approval) -> Result<RunHandle, CoreError> {
    let (run_id, approved, cancellation) = {
        let mut state = lock_unpoisoned(&inner.state);
        if state.emergency_stopped {
            return Err(CoreError::EmergencyStopped);
        }
        if state.active.is_some() {
            return Err(CoreError::RunAlreadyActive);
        }
        let approved = state
            .approvals
            .remove(&approval.id.get())
            .filter(|approved| approved.plan.id == approval.plan_id)
            .ok_or(CoreError::UnknownApproval)?;
        let report = evaluate(inner, &approved.plan, &state);
        if !report.is_executable() {
            return Err(CoreError::PlanRejected(rejection_issues(&report)));
        }

        let mut missing = Vec::new();
        for action in &approved.plan.actions {
            let granted = approved.grants.iter().any(|grant| grant.matches(action));
            if !granted {
                missing.push(action.id.clone());
            }
        }
        if !missing.is_empty() {
            return Err(CoreError::ApprovalIncomplete(missing));
        }

        let run_id = RunId::from_raw(state.next_run_id);
        state.next_run_id += 1;
        let cancellation = CancellationToken::new();
        state.active = Some(ActiveRun {
            run_id,
            plan_id: approved.plan.id.clone(),
            cancellation: cancellation.clone(),
        });
        (run_id, approved, cancellation)
    };

    let plan_id = approved.plan.id.clone();
    if let Err(error) = append_audit(
        inner,
        AuditEvent::RunStarted,
        Some(run_id),
        Some(&plan_id),
        None,
        format!("Trigger: {}", approved.plan.trigger.id),
    ) {
        cancellation.cancel();
        clear_active(inner, run_id);
        return Err(error);
    }

    let (sender, receiver) = mpsc::channel();
    let worker_inner = Arc::clone(inner);
    let worker_cancellation = cancellation.clone();
    let worker = thread::Builder::new()
        .name(format!("automation-run-{run_id}"))
        .spawn(move || run_worker(worker_inner, run_id, approved, worker_cancellation, sender));
    match worker {
        Ok(worker) => Ok(RunHandle {
            run_id,
            plan_id,
            api: Api {
                inner: Arc::clone(inner),
            },
            receiver,
            worker,
        }),
        Err(error) => {
            cancellation.cancel();
            clear_active(inner, run_id);
            let _ = append_audit(
                inner,
                AuditEvent::RunFailed,
                Some(run_id),
                Some(&plan_id),
                None,
                format!("Worker start failed: {error}"),
            );
            Err(CoreError::WorkerStart(error.to_string()))
        }
    }
}

fn run_worker(
    inner: Arc<Inner>,
    run_id: RunId,
    approved: ApprovedPlan,
    cancellation: CancellationToken,
    sender: mpsc::Sender<RunReport>,
) {
    let fallback_plan = approved.plan.clone();
    let result = catch_unwind(AssertUnwindSafe(|| {
        let _guard = ActiveRunGuard {
            inner: Arc::clone(&inner),
            run_id,
        };
        execute_run(&inner, run_id, approved, &cancellation)
    }));
    let report = result.unwrap_or_else(|panic| {
        let mut report = RunReport::new(run_id, &fallback_plan);
        report.status = RunStatus::Failed;
        report.error = Some(format!("Run worker panicked: {}", panic_message(panic)));
        report
    });
    let _ = sender.send(report);
}

fn execute_run(
    inner: &Arc<Inner>,
    run_id: RunId,
    approved: ApprovedPlan,
    cancellation: &CancellationToken,
) -> RunReport {
    let plan = approved.plan;
    let mut report = RunReport::new(run_id, &plan);

    for index in 0..plan.actions.len() {
        if let Some(status) = stop_status(inner, cancellation) {
            finish_stopped(inner, &mut report, index, status);
            return report;
        }

        let action = &plan.actions[index];
        let grant = approved
            .grants
            .iter()
            .find(|grant| grant.action_id() == &action.id && grant.matches(action));
        let registration = inner.registry.get(&action.kind);
        let registration = match (grant, registration) {
            (Some(_), Some(registration))
                if registration
                    .policy
                    .required_permission(action)
                    .map(|required| required == action.permission)
                    .unwrap_or(false) =>
            {
                registration
            }
            _ => {
                report.actions[index].message =
                    "Dispatch rejected: exact grant or worker policy binding changed".to_owned();
                report.status = RunStatus::Failed;
                report.error = Some(format!("Permission revalidation failed for {}", action.id));
                mark_remaining(
                    &mut report,
                    index + 1,
                    "Not run because dispatch revalidation failed.",
                );
                let _ = append_audit(
                    inner,
                    AuditEvent::RunFailed,
                    Some(run_id),
                    Some(&plan.id),
                    Some(action),
                    "Permission revalidation failed before dispatch",
                );
                return report;
            }
        };

        if let Err(error) = append_audit(
            inner,
            AuditEvent::ActionStarted,
            Some(run_id),
            Some(&plan.id),
            Some(action),
            action.reason.clone(),
        ) {
            report.actions[index].message = format!("Not dispatched because audit failed: {error}");
            report.status = RunStatus::AuditFailed;
            report.error = Some(error.to_string());
            mark_remaining(&mut report, index + 1, "Not run because audit failed.");
            return report;
        }

        let outcome = catch_unwind(AssertUnwindSafe(|| {
            let mut worker = registration.launcher.launch(action.clone(), cancellation)?;
            worker.wait(cancellation)
        }));
        let stopped = stop_status(inner, cancellation);

        if let Some(status) = stopped {
            let (message, output) = match outcome {
                Ok(Ok(output)) => (
                    "Worker returned after stop; side effects are indeterminate".to_owned(),
                    Some(output),
                ),
                Ok(Err(error)) => (
                    format!("Worker failed after stop; side effects are indeterminate: {error}"),
                    None,
                ),
                Err(panic) => (
                    format!(
                        "Worker panicked after stop; side effects are indeterminate: {}",
                        panic_message(panic)
                    ),
                    None,
                ),
            };
            report.actions[index].status = ActionReportStatus::Indeterminate;
            report.actions[index].message = message.clone();
            report.actions[index].output = output;
            let audit_result = append_audit(
                inner,
                AuditEvent::ActionIndeterminate,
                Some(run_id),
                Some(&plan.id),
                Some(action),
                message,
            );
            finish_stopped(inner, &mut report, index + 1, status);
            if let Err(error) = audit_result {
                report.error = Some(error.to_string());
                if report.status != RunStatus::EmergencyStopped {
                    report.status = RunStatus::AuditFailed;
                }
            }
            return report;
        }

        match outcome {
            Ok(Ok(output)) => {
                report.actions[index].status = ActionReportStatus::Succeeded;
                report.actions[index].message = "Worker completed".to_owned();
                report.actions[index].output = Some(output);
                if let Err(error) = append_audit(
                    inner,
                    AuditEvent::ActionSucceeded,
                    Some(run_id),
                    Some(&plan.id),
                    Some(action),
                    "Worker completed",
                ) {
                    report.status = RunStatus::AuditFailed;
                    report.error = Some(format!(
                        "Action completed but its result could not be audited: {error}"
                    ));
                    mark_remaining(&mut report, index + 1, "Not run because audit failed.");
                    return report;
                }
            }
            Ok(Err(error)) => {
                report.actions[index].status = ActionReportStatus::Failed;
                report.actions[index].message = error.to_string();
                report.status = RunStatus::Failed;
                report.error = Some(error.to_string());
                mark_remaining(
                    &mut report,
                    index + 1,
                    "Not run because an earlier action failed.",
                );
                let action_audit = append_audit(
                    inner,
                    AuditEvent::ActionFailed,
                    Some(run_id),
                    Some(&plan.id),
                    Some(action),
                    error.to_string(),
                );
                let run_audit = append_audit(
                    inner,
                    AuditEvent::RunFailed,
                    Some(run_id),
                    Some(&plan.id),
                    Some(action),
                    "Run stopped on action failure",
                );
                if let Err(audit_error) = action_audit.and(run_audit) {
                    report.status = RunStatus::AuditFailed;
                    report.error = Some(format!("{}; {audit_error}", error));
                }
                return report;
            }
            Err(panic) => {
                let message = format!("Worker panicked: {}", panic_message(panic));
                report.actions[index].status = ActionReportStatus::Failed;
                report.actions[index].message = message.clone();
                report.status = RunStatus::Failed;
                report.error = Some(message.clone());
                mark_remaining(
                    &mut report,
                    index + 1,
                    "Not run because an earlier action panicked.",
                );
                let action_audit = append_audit(
                    inner,
                    AuditEvent::ActionFailed,
                    Some(run_id),
                    Some(&plan.id),
                    Some(action),
                    message,
                );
                let run_audit = append_audit(
                    inner,
                    AuditEvent::RunFailed,
                    Some(run_id),
                    Some(&plan.id),
                    Some(action),
                    "Run stopped on worker panic",
                );
                if let Err(audit_error) = action_audit.and(run_audit) {
                    report.status = RunStatus::AuditFailed;
                    report.error = Some(audit_error.to_string());
                }
                return report;
            }
        }
    }

    if let Some(status) = stop_status(inner, cancellation) {
        finish_stopped(inner, &mut report, plan.actions.len(), status);
        return report;
    }

    report.status = RunStatus::Succeeded;
    if let Err(error) = append_audit(
        inner,
        AuditEvent::RunSucceeded,
        Some(run_id),
        Some(&plan.id),
        None,
        "All approved actions completed",
    ) {
        report.status = RunStatus::AuditFailed;
        report.error = Some(error.to_string());
    }
    report
}

fn finish_stopped(inner: &Inner, report: &mut RunReport, first_not_run: usize, status: RunStatus) {
    let message = match status {
        RunStatus::EmergencyStopped => "Not run because emergency stop was activated.",
        _ => "Not run because cancellation was requested.",
    };
    mark_remaining(report, first_not_run, message);
    report.status = status;
    let event = if status == RunStatus::EmergencyStopped {
        AuditEvent::EmergencyStopped
    } else {
        AuditEvent::RunCancelled
    };
    if let Err(error) = append_audit(
        inner,
        event,
        Some(report.run_id),
        Some(&report.plan_id),
        None,
        message,
    ) {
        report.error = Some(error.to_string());
        if status != RunStatus::EmergencyStopped {
            report.status = RunStatus::AuditFailed;
        }
    }
}

fn stop_status(inner: &Inner, cancellation: &CancellationToken) -> Option<RunStatus> {
    let state = lock_unpoisoned(&inner.state);
    if state.emergency_stopped {
        Some(RunStatus::EmergencyStopped)
    } else if cancellation.is_cancelled() {
        Some(RunStatus::Cancelled)
    } else {
        None
    }
}

fn cancel_run(inner: &Arc<Inner>, run_id: RunId) -> Result<(), CoreError> {
    let plan_id = {
        let state = lock_unpoisoned(&inner.state);
        let active = state
            .active
            .as_ref()
            .filter(|active| active.run_id == run_id)
            .ok_or(CoreError::UnknownRun(run_id))?;
        active.cancellation.cancel();
        Some(active.plan_id.clone())
    };
    append_audit(
        inner,
        AuditEvent::CancellationRequested,
        Some(run_id),
        plan_id.as_ref(),
        None,
        "Cancellation requested through typed API",
    )
}

fn emergency_stop(inner: &Arc<Inner>) -> Result<(), CoreError> {
    let changed = {
        let mut state = lock_unpoisoned(&inner.state);
        let changed = !state.emergency_stopped;
        state.emergency_stopped = true;
        state.approvals.clear();
        if let Some(active) = &state.active {
            active.cancellation.cancel();
        }
        changed
    };
    if changed {
        append_audit(
            inner,
            AuditEvent::EmergencyStopped,
            None,
            None,
            None,
            "Global emergency stop latched; active work cancelled and approvals invalidated",
        )?;
    }
    Ok(())
}

fn clear_active(inner: &Inner, run_id: RunId) {
    let mut state = lock_unpoisoned(&inner.state);
    if state
        .active
        .as_ref()
        .map(|active| active.run_id == run_id)
        .unwrap_or(false)
    {
        state.active = None;
    }
}

fn evaluate(inner: &Inner, plan: &Plan, state: &State) -> DryRunReport {
    let mut issues = validate_plan(plan);
    if state.emergency_stopped {
        issues.push(ValidationIssue::new(
            IssueCode::EmergencyStopped,
            "Emergency stop is latched",
        ));
    }
    if state.active.is_some() {
        issues.push(ValidationIssue::new(
            IssueCode::RunAlreadyActive,
            "Another automation run is active",
        ));
    }

    let mut seen = BTreeSet::new();
    let actions = plan
        .actions
        .iter()
        .enumerate()
        .map(|(index, action)| {
            let mut action_issues = validate_action(action);
            if index >= MAX_ACTIONS {
                action_issues.push(ValidationIssue::new(
                    IssueCode::TooManyActions,
                    format!("Action index {index} exceeds the plan limit"),
                ));
            }
            if !seen.insert(action.id.clone()) {
                action_issues.push(ValidationIssue::new(
                    IssueCode::DuplicateActionId,
                    format!("Duplicate action ID: {}", action.id),
                ));
            }
            let mut preview = None;
            match inner.registry.get(&action.kind) {
                None => action_issues.push(ValidationIssue::new(
                    IssueCode::UnknownAction,
                    format!("No action registered for {}", action.kind),
                )),
                Some(registration) => {
                    match registration.policy.required_permission(action) {
                        Ok(required) => {
                            if required != action.permission {
                                action_issues.push(ValidationIssue::new(
                                    IssueCode::PermissionMismatch,
                                    format!(
                                        "Action permission {}:{} does not match required permission {}:{}",
                                        action.permission.capability,
                                        action.permission.resource,
                                        required.capability,
                                        required.resource
                                    ),
                                ));
                            }
                            match registration.policy.describe(action) {
                                Ok(description) => preview = Some(description),
                                Err(error) => action_issues.push(ValidationIssue::new(
                                    IssueCode::InvalidInput,
                                    format!("Could not prepare dry-run output: {error}"),
                                )),
                            }
                        }
                        Err(error) => action_issues.push(ValidationIssue::new(
                            IssueCode::InvalidInput,
                            error.to_string(),
                        )),
                    }
                }
            }
            if state.emergency_stopped && action_issues.is_empty() {
                action_issues.push(ValidationIssue::new(
                    IssueCode::EmergencyStopped,
                    "Emergency stop prevents dispatch",
                ));
            }
            let decision = match action_issues.first() {
                Some(issue) => ActionDecision::Denied(issue.clone()),
                None => ActionDecision::Allowed,
            };
            PlannedAction {
                index,
                action: action.clone(),
                decision,
                preview,
            }
        })
        .collect();

    DryRunReport {
        plan_id: plan.id.clone(),
        trigger: plan.trigger.clone(),
        actions,
        issues,
    }
}

fn rejection_issues(report: &DryRunReport) -> Vec<ValidationIssue> {
    let mut issues = report.issues.clone();
    issues.extend(
        report
            .actions
            .iter()
            .filter_map(|planned| match &planned.decision {
                ActionDecision::Allowed => None,
                ActionDecision::Denied(issue) => Some(issue.clone()),
            }),
    );
    issues
}

fn validate_plan(plan: &Plan) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    if let Err(issue) = validate_identifier(plan.id.as_str(), "plan ID") {
        issues.push(issue);
    }
    if let Err(issue) = validate_identifier(&plan.name, "plan name") {
        issues.push(issue);
    }
    if let Err(issue) = validate_trigger(plan) {
        issues.push(issue);
    }
    if plan.actions.is_empty() {
        issues.push(ValidationIssue::new(
            IssueCode::EmptyPlan,
            "A plan must contain at least one action",
        ));
    }
    if plan.actions.len() > MAX_ACTIONS {
        issues.push(ValidationIssue::new(
            IssueCode::TooManyActions,
            format!(
                "Plan contains {} actions; limit is {MAX_ACTIONS}",
                plan.actions.len()
            ),
        ));
    }
    issues
}

fn validate_trigger(plan: &Plan) -> Result<(), ValidationIssue> {
    let result = (|| {
        validate_identifier(plan.trigger.id.as_str(), "trigger ID")?;
        validate_identifier(&plan.trigger.name, "trigger name")?;
        match &plan.trigger.kind {
            TriggerKind::Manual => Ok(()),
            TriggerKind::UserDefined(trigger) => {
                validate_identifier(&trigger.source, "user trigger source")?;
                validate_identifier(&trigger.event, "user trigger event")?;
                Ok(())
            }
        }
    })();
    result.map_err(|issue: ValidationIssue| {
        ValidationIssue::new(IssueCode::InvalidTrigger, issue.message)
    })
}

fn validate_action(action: &Action) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    if let Err(issue) = validate_identifier(action.id.as_str(), "action ID") {
        issues.push(ValidationIssue::new(
            IssueCode::InvalidAction,
            issue.message,
        ));
    }
    if let Err(issue) = validate_identifier(action.kind.as_str(), "action kind") {
        issues.push(ValidationIssue::new(
            IssueCode::InvalidAction,
            issue.message,
        ));
    }
    if action.reason.trim().is_empty() {
        issues.push(ValidationIssue::new(
            IssueCode::EmptyReason,
            format!("Action {} has no reason", action.id),
        ));
    } else if action.reason.chars().count() > MAX_TEXT_LENGTH {
        issues.push(ValidationIssue::new(
            IssueCode::InvalidAction,
            format!("Action {} reason is too long", action.id),
        ));
    }
    if let Err(issue) = validate_permission(&action.permission) {
        issues.push(issue);
    }
    if action.input.len() > MAX_PARAMETERS {
        issues.push(ValidationIssue::new(
            IssueCode::InvalidInput,
            format!("Action {} has too many input fields", action.id),
        ));
    }
    for (key, value) in &action.input {
        if let Err(issue) = validate_identifier(key, "input key") {
            issues.push(ValidationIssue::new(IssueCode::InvalidInput, issue.message));
        }
        if let Err(issue) = validate_value(value, 1) {
            issues.push(issue);
        }
    }
    issues
}

fn validate_permission(permission: &Permission) -> Result<(), ValidationIssue> {
    validate_identifier(permission.capability.as_str(), "permission capability")
        .map_err(|issue| ValidationIssue::new(IssueCode::InvalidPermission, issue.message))?;
    validate_identifier(permission.resource.as_str(), "permission resource")
        .map_err(|issue| ValidationIssue::new(IssueCode::InvalidPermission, issue.message))?;
    if permission.capability.as_str() == "*" || permission.resource.as_str() == "*" {
        return Err(ValidationIssue::new(
            IssueCode::InvalidPermission,
            "Wildcard permissions are not allowed",
        ));
    }
    Ok(())
}

fn validate_value(value: &Value, depth: usize) -> Result<(), ValidationIssue> {
    if depth > MAX_PARAMETER_DEPTH {
        return Err(ValidationIssue::new(
            IssueCode::InvalidInput,
            "Input nesting exceeds the plan limit",
        ));
    }
    match value {
        Value::Bool(_) | Value::Integer(_) => Ok(()),
        Value::Text(text) => {
            if text.chars().count() > MAX_TEXT_LENGTH {
                Err(ValidationIssue::new(
                    IssueCode::InvalidInput,
                    "Text input exceeds the plan limit",
                ))
            } else {
                Ok(())
            }
        }
        Value::List(values) => {
            if values.len() > MAX_COLLECTION_ITEMS {
                return Err(ValidationIssue::new(
                    IssueCode::InvalidInput,
                    "List input exceeds the plan limit",
                ));
            }
            for value in values {
                validate_value(value, depth + 1)?;
            }
            Ok(())
        }
        Value::Map(values) => {
            if values.len() > MAX_COLLECTION_ITEMS {
                return Err(ValidationIssue::new(
                    IssueCode::InvalidInput,
                    "Map input exceeds the plan limit",
                ));
            }
            for (key, value) in values {
                validate_identifier(key, "input map key").map_err(|issue| {
                    ValidationIssue::new(IssueCode::InvalidInput, issue.message)
                })?;
                validate_value(value, depth + 1)?;
            }
            Ok(())
        }
    }
}

fn validate_identifier(value: &str, label: &str) -> Result<(), ValidationIssue> {
    if value.trim().is_empty() {
        return Err(ValidationIssue::new(
            IssueCode::InvalidPlan,
            format!("{label} must not be empty"),
        ));
    }
    if value.chars().count() > MAX_NAME_LENGTH {
        return Err(ValidationIssue::new(
            IssueCode::InvalidPlan,
            format!("{label} exceeds {MAX_NAME_LENGTH} characters"),
        ));
    }
    Ok(())
}

fn append_audit(
    inner: &Inner,
    event: AuditEvent,
    run_id: Option<RunId>,
    plan_id: Option<&PlanId>,
    action: Option<&Action>,
    detail: impl Into<String>,
) -> Result<(), CoreError> {
    let mut entry = AuditEntry::new(
        inner.next_audit_sequence.fetch_add(1, Ordering::SeqCst),
        event,
    );
    entry.run_id = run_id;
    entry.plan_id = plan_id.cloned();
    entry.action_id = action.map(|action| action.id.clone());
    entry.permission = action.map(|action| action.permission.clone());
    entry.detail = detail
        .into()
        .chars()
        .take(MAX_AUDIT_DETAIL_LENGTH)
        .collect();
    inner.audit.append(entry)?;
    Ok(())
}

fn mark_remaining(report: &mut RunReport, start: usize, message: &str) {
    for action in report.actions.iter_mut().skip(start) {
        if action.status == ActionReportStatus::NotRun {
            action.message = message.to_owned();
        }
    }
}

fn panic_message(panic: Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = panic.downcast_ref::<&str>() {
        (*message).to_owned()
    } else if let Some(message) = panic.downcast_ref::<String>() {
        message.clone()
    } else {
        "unknown panic payload".to_owned()
    }
}

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
