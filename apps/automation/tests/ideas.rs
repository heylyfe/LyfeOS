mod idea_common;

use automation_core::ideas::*;
use automation_core::{
    Action, ActionError, ActionId, Approval, ApprovalAuthority, AuditEntry, AuditEvent,
    AutomationApi, DryRunReport, EmergencyStopReset, ExplicitConsent, IdeaUndoReceipt,
    JarvisCoreAdapter, Permission, Plan, PlanApprover, PlanId, RunStatus, Value,
};
use idea_common::{calls, core, idea_output, run_approved, text_input, Calls, Handler};
use std::sync::{Arc, Mutex};

static_assertions::assert_not_impl_any!(
    JarvisFrontEnd: AutomationApi,
    PlanApprover,
    EmergencyStopReset
);

struct FakeUndoVerifier;

impl IdeaUndoVerifier for FakeUndoVerifier {
    fn verify(&self, receipt: &IdeaUndoReceipt) -> Result<String, IdeaError> {
        if receipt.instructions.trim().is_empty() {
            Err(IdeaError::new("missing undo instructions"))
        } else {
            Ok(format!("verified {}", receipt.kind))
        }
    }
}

#[derive(Clone)]
struct FakeDetector {
    current: Arc<Mutex<Option<GameSession>>>,
}

impl FakeDetector {
    fn new() -> Self {
        Self {
            current: Arc::new(Mutex::new(None)),
        }
    }

    fn set(&self, game: Option<GameSession>) {
        *self.current.lock().unwrap() = game;
    }
}

impl GameDetector for FakeDetector {
    fn current_game(&self) -> Result<Option<GameSession>, IdeaError> {
        Ok(self.current.lock().unwrap().clone())
    }
}

#[derive(Clone)]
struct GamingFake {
    calls: Calls,
}

impl GamingFake {
    fn record(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }
}

impl OwnJobController for GamingFake {
    fn pause_own_jobs(&self, jobs: &[OwnedJob]) -> Result<(), IdeaError> {
        self.record(format!(
            "pause:{}",
            jobs.iter()
                .map(|job| job.as_str())
                .collect::<Vec<_>>()
                .join(",")
        ));
        Ok(())
    }

    fn resume_own_jobs(&self, jobs: &[OwnedJob]) -> Result<(), IdeaError> {
        self.record(format!(
            "resume:{}",
            jobs.iter()
                .map(|job| job.as_str())
                .collect::<Vec<_>>()
                .join(",")
        ));
        Ok(())
    }
}

impl ResourceEngineAdapter for GamingFake {
    fn set_gaming_mode(&self, active: bool) -> Result<(), IdeaError> {
        self.record(format!("resource:{active}"));
        Ok(())
    }
}

#[test]
fn gaming_mode_proposes_then_approves_only_owned_job_pause_and_restore() {
    let detector = FakeDetector::new();
    let planner = GamingModePlanner;
    assert!(planner.detect(&detector, false).unwrap().plan.is_none());
    detector.set(Some(GameSession {
        id: "game-1".to_owned(),
        name: "Fake Game".to_owned(),
    }));
    let detection = planner.detect(&detector, false).unwrap();
    assert!(detection.playing);
    let pause = detection.plan.unwrap();
    let game_calls = calls();
    let fake = GamingFake {
        calls: Arc::clone(&game_calls),
    };
    let handler_fake = fake.clone();
    let handler: Arc<Handler> = Arc::new(move |action: Action| {
        match action.kind.as_str() {
            GAMING_PAUSE_ACTION => {
                handler_fake.pause_own_jobs(&OwnedJob::ALL)?;
                handler_fake.set_gaming_mode(true)?;
            }
            GAMING_RESUME_ACTION => {
                handler_fake.set_gaming_mode(false)?;
                handler_fake.resume_own_jobs(&OwnedJob::ALL)?;
            }
            _ => return Err(ActionError::new("unexpected gaming action")),
        }
        Ok(idea_output(&action, "owned gaming transition recorded"))
    });
    let core = core(&[GAMING_PAUSE_ACTION, GAMING_RESUME_ACTION], handler);

    assert!(core.api().dry_run(&pause).unwrap().is_executable());
    assert!(game_calls.lock().unwrap().is_empty());
    let pause_report = run_approved(&core, &pause);
    assert_eq!(pause_report.status, RunStatus::Succeeded);
    let receipt = pause_report.actions[0]
        .output
        .as_ref()
        .unwrap()
        .idea_undo
        .as_ref()
        .unwrap();
    assert!(FakeUndoVerifier.verify(receipt).unwrap().contains("gaming"));

    detector.set(None);
    let detection = planner.detect(&detector, true).unwrap();
    assert!(!detection.playing);
    let resume = detection.plan.unwrap();
    let calls_before_dry_run = game_calls.lock().unwrap().len();
    assert!(core.api().dry_run(&resume).unwrap().is_executable());
    assert_eq!(game_calls.lock().unwrap().len(), calls_before_dry_run);
    assert_eq!(run_approved(&core, &resume).status, RunStatus::Succeeded);

    let calls = game_calls.lock().unwrap().join("\n");
    assert!(calls.contains("pause:automation-update,automation-backup,automation-indexing"));
    assert!(calls.contains("resume:automation-update,automation-backup,automation-indexing"));
    assert!(calls.contains("resource:true"));
    assert!(calls.contains("resource:false"));
    assert!(!calls.to_lowercase().contains("defender"));
    assert!(!calls.to_lowercase().contains("windows update"));
    assert!(!calls.to_lowercase().contains("anti-cheat"));
}

#[test]
fn logical_policy_rejects_escalation_misleading_prose_and_protected_jobs() {
    let effect_calls = calls();
    let handler_calls = Arc::clone(&effect_calls);
    let handler: Arc<Handler> = Arc::new(move |action: Action| {
        handler_calls.lock().unwrap().push("unexpected".to_owned());
        Ok(idea_output(&action, "must not execute"))
    });
    let core = core(&["example.sort_downloads", GAMING_PAUSE_ACTION], handler);
    let valid = idea_action(
        "sort",
        "example.sort_downloads",
        "example.file.organize",
        "/example/downloads",
        "Review sort",
        "Recipe prose is not authoritative",
        "Recipe undo prose is not authoritative",
    )
    .with_input("folder", Value::Text("/example/downloads".to_owned()))
    .with_input("by_type", Value::Bool(true));
    let plan = Plan::new(
        "sort-policy",
        "Sort policy",
        automation_core::Trigger::manual("sort-policy", "Sort policy"),
        vec![valid.clone()],
    );
    let report = core.api().dry_run(&plan).unwrap();
    assert!(report.is_executable());
    let preview = report.actions[0].preview.as_ref().unwrap();
    assert!(preview.summary.contains("Sort /example/downloads"));
    assert!(!preview.summary.contains("not authoritative"));
    assert!(preview.undo_notes.contains("Move each categorized file"));

    let mut escalated = valid.clone();
    escalated.permission = Permission::new("example.everything", "/");
    escalated.input.insert(
        "capability".to_owned(),
        Value::Text("example.everything".to_owned()),
    );
    escalated
        .input
        .insert("resource".to_owned(), Value::Text("/".to_owned()));
    let escalated_plan = Plan::new(
        "sort-escalated",
        "Escalated sort",
        automation_core::Trigger::manual("sort-escalated", "Escalated sort"),
        vec![escalated],
    );
    assert!(!core.api().dry_run(&escalated_plan).unwrap().is_executable());

    let mut gaming = GamingModePlanner.transition_plan(
        true,
        &GameSession {
            id: "game-1".to_owned(),
            name: "Fake Game".to_owned(),
        },
    );
    gaming.actions[0].input.insert(
        "jobs".to_owned(),
        Value::List(vec![
            Value::Text("automation-update".to_owned()),
            Value::Text("defender".to_owned()),
        ]),
    );
    assert!(!core.api().dry_run(&gaming).unwrap().is_executable());
    assert!(effect_calls.lock().unwrap().is_empty());
}

#[derive(Clone)]
struct ProjectFake {
    calls: Calls,
}

impl ProjectFake {
    fn record(&self, call: &str) {
        self.calls.lock().unwrap().push(call.to_owned());
    }
}

impl ProjectFolderPort for ProjectFake {
    fn open_folder(&self, _request: &ProjectRequest) -> Result<(), IdeaError> {
        self.record("folder");
        Ok(())
    }
}

impl TerminalSessionPort for ProjectFake {
    fn open_terminal(&self, _request: &ProjectRequest) -> Result<(), IdeaError> {
        self.record("terminal");
        Ok(())
    }
}

impl WorkspaceLayoutPort for ProjectFake {
    fn open_workspace(&self, _request: &ProjectRequest) -> Result<(), IdeaError> {
        self.record("workspace");
        Ok(())
    }
}

impl AudioOutputPort for ProjectFake {
    fn set_audio_output(&self, _request: &ProjectRequest) -> Result<(), IdeaError> {
        self.record("audio");
        Ok(())
    }
}

#[test]
fn project_open_has_four_exact_permissions_and_no_effects_before_approval() {
    let request = ProjectRequest {
        folder: "/example/project".to_owned(),
        terminal_session: "/example/terminal".to_owned(),
        workspace_layout: "/example/workspace".to_owned(),
        audio_output: "/example/audio".to_owned(),
    };
    let plan = ProjectOpenPlanner.plan(&request).unwrap();
    assert_eq!(plan.actions.len(), 4);
    let permissions = plan
        .actions
        .iter()
        .map(|action| {
            format!(
                "{}:{}",
                action.permission.capability.as_str(),
                action.permission.resource.as_str()
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        permissions,
        vec![
            "project.folder.open:/example/project",
            "project.terminal.open:/example/terminal",
            "project.workspace.open:/example/workspace",
            "project.audio.set:/example/audio"
        ]
    );
    let project_calls = calls();
    let fake = ProjectFake {
        calls: Arc::clone(&project_calls),
    };
    let handler_fake = fake.clone();
    let handler_request = request.clone();
    let handler: Arc<Handler> = Arc::new(move |action: Action| {
        match action.kind.as_str() {
            PROJECT_FOLDER_ACTION => handler_fake.open_folder(&handler_request)?,
            PROJECT_TERMINAL_ACTION => handler_fake.open_terminal(&handler_request)?,
            PROJECT_WORKSPACE_ACTION => handler_fake.open_workspace(&handler_request)?,
            PROJECT_AUDIO_ACTION => handler_fake.set_audio_output(&handler_request)?,
            _ => return Err(ActionError::new("unexpected project action")),
        }
        Ok(idea_output(&action, "project port called"))
    });
    let core = core(
        &[
            PROJECT_FOLDER_ACTION,
            PROJECT_TERMINAL_ACTION,
            PROJECT_WORKSPACE_ACTION,
            PROJECT_AUDIO_ACTION,
        ],
        handler,
    );

    let dry_run = core.api().dry_run(&plan).unwrap();
    assert!(dry_run.is_executable());
    assert!(project_calls.lock().unwrap().is_empty());
    let report = run_approved(&core, &plan);

    assert_eq!(report.status, RunStatus::Succeeded);
    assert_eq!(
        *project_calls.lock().unwrap(),
        vec!["folder", "terminal", "workspace", "audio"]
    );
    assert!(report.actions.iter().all(|action| action
        .output
        .as_ref()
        .unwrap()
        .idea_undo
        .is_some()));
}

#[derive(Clone)]
struct FakeSensor {
    sample: SensorSample,
}

impl SensorPort for FakeSensor {
    fn sample(&self) -> Result<SensorSample, IdeaError> {
        Ok(self.sample.clone())
    }
}

#[derive(Clone)]
struct FakeNotifier {
    calls: Calls,
}

impl NotifierPort for FakeNotifier {
    fn notify(&self, notice: &AlertNotice) -> Result<(), IdeaError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("{}:{}", notice.kind.as_str(), notice.resource));
        Ok(())
    }
}

#[test]
fn sensor_thresholds_create_notification_only_plans() {
    let sensor = FakeSensor {
        sample: SensorSample {
            disk: Some(DiskSample {
                resource: "disk:C".to_owned(),
                free_bytes: 100,
            }),
            temperature: Some(TemperatureSample {
                resource: "sensor:cpu".to_owned(),
                millicelsius: 95_000,
            }),
        },
    };
    let alert = AlertPlanner
        .evaluate(
            &sensor,
            AlertThresholds {
                min_free_disk_bytes: 1_000,
                max_temperature_millicelsius: 90_000,
            },
        )
        .unwrap();
    assert_eq!(alert.notices.len(), 2);
    let plan = alert.plan.unwrap();
    assert!(plan
        .actions
        .iter()
        .all(|action| action.kind.as_str() == ALERT_NOTIFY_ACTION));
    let notices = Arc::new(alert.notices);
    let alert_calls = calls();
    let notifier = FakeNotifier {
        calls: Arc::clone(&alert_calls),
    };
    let handler_notices = Arc::clone(&notices);
    let handler: Arc<Handler> = Arc::new(move |action: Action| {
        let resource = text_input(&action, "resource");
        let notice = handler_notices
            .iter()
            .find(|notice| notice.resource == resource)
            .unwrap();
        notifier.notify(notice)?;
        Ok(idea_output(&action, "notification recorded"))
    });
    let core = core(&[ALERT_NOTIFY_ACTION], handler);

    assert!(core.api().dry_run(&plan).unwrap().is_executable());
    assert!(alert_calls.lock().unwrap().is_empty());
    let report = run_approved(&core, &plan);
    assert_eq!(report.status, RunStatus::Succeeded);
    assert_eq!(alert_calls.lock().unwrap().len(), 2);
    assert!(report.actions.iter().all(|action| action
        .output
        .as_ref()
        .unwrap()
        .idea_undo
        .is_some()));

    let normal = FakeSensor {
        sample: SensorSample::default(),
    };
    assert!(AlertPlanner
        .evaluate(
            &normal,
            AlertThresholds {
                min_free_disk_bytes: 1_000,
                max_temperature_millicelsius: 90_000,
            },
        )
        .unwrap()
        .plan
        .is_none());
}

struct FakeApprovalUi {
    authority: ApprovalAuthority,
    calls: Calls,
}

impl ApprovalUiPort for FakeApprovalUi {
    fn approve(&self, plan: &Plan, report: &DryRunReport) -> Result<Approval, IdeaError> {
        if !report.is_executable() {
            return Err(IdeaError::new("UI cannot approve a failed dry run"));
        }
        let ids = plan
            .actions
            .iter()
            .map(|action| action.id.clone())
            .collect::<Vec<_>>();
        let approval = self
            .authority
            .approve(plan, &ids, ExplicitConsent::new("ui-user"))?;
        self.calls.lock().unwrap().push("ui-approved".to_owned());
        Ok(approval)
    }
}

#[test]
fn jarvis_reads_back_a_proposal_but_only_the_ui_can_approve_execution() {
    let execution_calls = calls();
    let handler_calls = Arc::clone(&execution_calls);
    let handler: Arc<Handler> = Arc::new(move |action: Action| {
        handler_calls.lock().unwrap().push("executed".to_owned());
        Ok(idea_output(&action, "executed after UI approval"))
    });
    let core = core(&["example.sort_downloads"], handler);
    let frontend = JarvisFrontEnd::new(JarvisCoreAdapter::new(core.api()));
    let plan = Plan::new(
        "tidy-downloads",
        "Tidy my downloads",
        automation_core::Trigger::manual("tidy-downloads", "Tidy my downloads"),
        vec![idea_action(
            "tidy-downloads",
            "example.sort_downloads",
            "example.file.organize",
            "/example/downloads",
            "Tidy only the reviewed downloads folder",
            "Sort /example/downloads into categories",
            "Move every file back to its recorded original path",
        )
        .with_input("folder", Value::Text("/example/downloads".to_owned()))
        .with_input("by_type", Value::Bool(true))],
    );

    let proposal = frontend
        .propose(
            "Tidy my downloads",
            "A local dry-run-only JARVIS proposal",
            automation_core::RiskLabel::Medium,
            &plan,
        )
        .unwrap();
    assert!(proposal.approval_required());
    assert!(proposal.dry_run.is_executable());
    assert!(proposal.summary.read_aloud.contains("Tidy my downloads"));
    assert!(proposal.summary.read_aloud.contains("No action has run"));
    assert!(execution_calls.lock().unwrap().is_empty());

    let ui = FakeApprovalUi {
        authority: core.approval_authority(),
        calls: Arc::clone(&execution_calls),
    };
    let approval = ui.approve(&plan, &proposal.dry_run).unwrap();
    assert_eq!(*execution_calls.lock().unwrap(), vec!["ui-approved"]);
    let report = core.api().start(approval).unwrap().wait();
    assert_eq!(report.status, RunStatus::Succeeded);
    assert_eq!(
        *execution_calls.lock().unwrap(),
        vec!["ui-approved", "executed"]
    );
}

fn audit_entry(sequence: u64, timestamp: u128, event: AuditEvent) -> AuditEntry {
    AuditEntry {
        sequence,
        timestamp_unix_ms: timestamp,
        event,
        run_id: None,
        plan_id: Some(PlanId::from("day-plan")),
        action_id: Some(ActionId::from(format!("action-{sequence}"))),
        permission: Some(Permission::new("test.read", "audit")),
        detail: format!("action {sequence}"),
    }
}

#[test]
fn end_of_day_summary_is_friendly_bounded_and_read_only() {
    let mut entries = (1..=10)
        .map(|sequence| audit_entry(sequence, sequence as u128, AuditEvent::ActionSucceeded))
        .collect::<Vec<_>>();
    entries.push(audit_entry(11, 11, AuditEvent::ActionFailed));
    entries.push(audit_entry(12, 12, AuditEvent::RunCancelled));
    entries.push(audit_entry(13, 13, AuditEvent::EmergencyStopped));
    entries.push(audit_entry(14, 14, AuditEvent::ActionSucceeded));

    let summary = EndOfDaySummary::from_audit(&entries, 0, 14).unwrap();

    assert_eq!(summary.completed_actions, 10);
    assert_eq!(summary.failed_actions, 1);
    assert_eq!(summary.cancelled_runs, 1);
    assert_eq!(summary.emergency_stops, 1);
    assert_eq!(summary.lines.len(), 8);
    assert!(summary.headline.contains("10 actions completed"));
    assert!(summary.read_aloud.contains("paper crane stays folded"));
    assert_eq!(summary.receipt.kind, "read_only.end_of_day_summary");
    assert!(summary.receipt.instructions.contains("read-only"));
}
