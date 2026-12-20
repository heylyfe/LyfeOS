use automation_core::{
    verify_undo, Action, ActionDecision, ActionError, ActionId, ActionKind, ActionOutput,
    ActionPolicy, ActionWorker, Approval, BuiltinPolicy, CancellationToken, Core, ExplicitConsent,
    IssueCode, MemoryAuditLog, Permission, Plan, ProcessWorkerLauncher, RunStatus, Trigger,
    UndoOperation, Value, WorkerLauncher, BUILTIN_ACTION_KINDS, COPY_ACTION_KIND, MOVE_ACTION_KIND,
    OPEN_ACTION_KIND,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

struct CountingLauncher {
    launches: Arc<AtomicUsize>,
}

struct CountingWorker;

impl WorkerLauncher for CountingLauncher {
    fn launch(
        &self,
        _action: Action,
        cancellation: &CancellationToken,
    ) -> Result<Box<dyn ActionWorker>, ActionError> {
        cancellation.check()?;
        self.launches.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(CountingWorker))
    }
}

impl ActionWorker for CountingWorker {
    fn wait(&mut self, _cancellation: &CancellationToken) -> Result<ActionOutput, ActionError> {
        Ok(ActionOutput::new("fake built-in completed"))
    }
}

struct TestDirectory {
    path: PathBuf,
}

impl TestDirectory {
    fn new(label: &str) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "automation-builtins-{label}-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self { path }
    }

    fn source(&self) -> PathBuf {
        let source = self.path.join("source.txt");
        fs::write(&source, b"payload").unwrap();
        source
    }

    fn folder(&self) -> PathBuf {
        let folder = self.path.join("folder");
        fs::create_dir(&folder).unwrap();
        folder
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn fake_core() -> (Core, Arc<AtomicUsize>) {
    let launches = Arc::new(AtomicUsize::new(0));
    let launcher = Arc::new(CountingLauncher {
        launches: Arc::clone(&launches),
    });
    (core_with_launcher(launcher), launches)
}

fn process_core() -> Core {
    core_with_launcher(Arc::new(ProcessWorkerLauncher::new(env!(
        "CARGO_BIN_EXE_automation-worker"
    ))))
}

fn core_with_launcher(launcher: Arc<dyn WorkerLauncher>) -> Core {
    let mut builder = Core::builder(Arc::new(MemoryAuditLog::default()));
    for kind in BUILTIN_ACTION_KINDS {
        builder
            .register_action(
                ActionKind::from(kind),
                Arc::new(BuiltinPolicy),
                launcher.clone(),
            )
            .unwrap();
    }
    builder.build()
}

fn action(kind: &str, source: &Path, folder: Option<&Path>) -> Action {
    let mut action = Action::new(
        ActionId::from(format!("{kind}-action")),
        ActionKind::from(kind),
        Permission::new("unset", "unset"),
        format!("Test {kind}"),
    );
    match kind {
        COPY_ACTION_KIND | MOVE_ACTION_KIND => {
            action = action
                .with_input("source", Value::Text(source.to_string_lossy().into_owned()))
                .with_input(
                    "folder",
                    Value::Text(folder.unwrap().to_string_lossy().into_owned()),
                );
        }
        OPEN_ACTION_KIND => {
            action = action.with_input("path", Value::Text(source.to_string_lossy().into_owned()));
        }
        _ => panic!("unknown built-in kind"),
    }
    action.permission = BuiltinPolicy.required_permission(&action).unwrap();
    action
}

fn plan(action: Action) -> Plan {
    Plan::new(
        "builtin-plan",
        "Built-in action test",
        Trigger::manual("builtin-trigger", "Explicit built-in test"),
        vec![action],
    )
}

fn approve(core: &Core, plan: &Plan) -> Approval {
    let ids: Vec<ActionId> = plan
        .actions
        .iter()
        .map(|action| action.id.clone())
        .collect();
    core.approval_authority()
        .approve(plan, &ids, ExplicitConsent::new("builtin-test"))
        .unwrap()
}

#[test]
fn copy_dry_run_has_exact_resource_preview_and_undo_notes() {
    let directory = TestDirectory::new("copy-dry-run");
    let source = directory.source();
    let folder = directory.folder();
    let action = action(COPY_ACTION_KIND, &source, Some(&folder));
    let canonical_source = fs::canonicalize(&source).unwrap();
    let destination = fs::canonicalize(&folder).unwrap().join("source.txt");
    let expected_resource = serde_json::to_string(&vec![
        canonical_source.to_str().unwrap(),
        destination.to_str().unwrap(),
    ])
    .unwrap();
    assert_eq!(action.permission.capability.as_str(), "file.copy");
    assert_eq!(action.permission.resource.as_str(), expected_resource);
    let (core, launches) = fake_core();

    let report = core.api().dry_run(&plan(action)).unwrap();

    assert!(report.is_executable());
    let preview = report.actions[0].preview.as_ref().unwrap();
    assert!(preview.summary.contains("Copy"));
    assert!(preview.summary.contains("source is unchanged"));
    assert!(preview.undo_notes.contains("delete only"));
    assert!(preview.undo_notes.contains("partial destination"));
    assert_eq!(launches.load(Ordering::SeqCst), 0);
    assert!(!destination.exists());
    assert_eq!(fs::read(source).unwrap(), b"payload");
}

#[test]
fn move_dry_run_has_preview_and_undo_notes_without_side_effects() {
    let directory = TestDirectory::new("move-dry-run");
    let source = directory.source();
    let folder = directory.folder();
    let action = action(MOVE_ACTION_KIND, &source, Some(&folder));
    let (core, launches) = fake_core();

    let report = core.api().dry_run(&plan(action)).unwrap();

    assert!(report.is_executable());
    let preview = report.actions[0].preview.as_ref().unwrap();
    assert!(preview.summary.contains("hard link and unlink"));
    assert!(preview.summary.contains("never overwritten"));
    assert!(
        preview.undo_notes.contains("Both names exist")
            || preview.undo_notes.contains("both names")
    );
    assert!(preview.undo_notes.contains("Cross-filesystem"));
    assert_eq!(launches.load(Ordering::SeqCst), 0);
    assert!(source.exists());
    assert!(!folder.join("source.txt").exists());
}

#[test]
fn open_dry_run_has_undo_notes_and_never_launches_an_application() {
    let directory = TestDirectory::new("open-dry-run");
    let source = directory.source();
    let action = action(OPEN_ACTION_KIND, &source, None);
    let (core, launches) = fake_core();

    let report = core.api().dry_run(&plan(action)).unwrap();

    assert!(report.is_executable());
    let preview = report.actions[0].preview.as_ref().unwrap();
    assert!(preview.summary.contains("default application"));
    assert!(preview.undo_notes.contains("no reliable automatic undo"));
    assert!(preview.undo_notes.contains("trusted files"));
    assert_eq!(launches.load(Ordering::SeqCst), 0);
    assert_eq!(fs::read(source).unwrap(), b"payload");
}

#[test]
fn copy_runs_in_the_real_worker_without_changing_the_source() {
    let directory = TestDirectory::new("copy-worker");
    let source = directory.source();
    let folder = directory.folder();
    let destination = folder.join("source.txt");
    let core = process_core();
    let plan = plan(action(COPY_ACTION_KIND, &source, Some(&folder)));
    let approval = approve(&core, &plan);

    let report = core.api().start(approval).unwrap().wait();

    assert_eq!(report.status, RunStatus::Succeeded, "{:?}", report.error);
    assert_eq!(fs::read(&destination).unwrap(), b"payload");
    assert_eq!(fs::read(&source).unwrap(), b"payload");
    let receipt = report.actions[0]
        .output
        .as_ref()
        .unwrap()
        .undo
        .as_ref()
        .unwrap();
    assert_eq!(receipt.operation, UndoOperation::Copy);
    assert_eq!(receipt.source_sha256, receipt.destination_sha256);
    assert!(verify_undo(receipt)
        .unwrap()
        .message
        .contains("identities verified"));
    assert!(destination.exists());
    assert!(source.exists());
}

#[test]
fn move_runs_in_the_real_worker_without_overwriting() {
    let directory = TestDirectory::new("move-worker");
    let source = directory.source();
    let folder = directory.folder();
    let destination = folder.join("source.txt");
    let core = process_core();
    let plan = plan(action(MOVE_ACTION_KIND, &source, Some(&folder)));
    let approval = approve(&core, &plan);

    let report = core.api().start(approval).unwrap().wait();

    assert_eq!(report.status, RunStatus::Succeeded, "{:?}", report.error);
    assert!(!source.exists());
    assert_eq!(fs::read(&destination).unwrap(), b"payload");
    let receipt = report.actions[0]
        .output
        .as_ref()
        .unwrap()
        .undo
        .as_ref()
        .unwrap();
    assert_eq!(receipt.operation, UndoOperation::Move);
    assert!(verify_undo(receipt)
        .unwrap()
        .message
        .contains("original source is absent"));
    assert!(!source.exists());
    assert!(destination.exists());
}

#[test]
fn undo_verification_stops_when_copy_content_changes() {
    let directory = TestDirectory::new("undo-copy-changed");
    let source = directory.source();
    let folder = directory.folder();
    let destination = folder.join("source.txt");
    let core = process_core();
    let plan = plan(action(COPY_ACTION_KIND, &source, Some(&folder)));
    let approval = approve(&core, &plan);
    let report = core.api().start(approval).unwrap().wait();
    let receipt = report.actions[0]
        .output
        .as_ref()
        .unwrap()
        .undo
        .as_ref()
        .unwrap()
        .clone();
    fs::write(&destination, b"changed").unwrap();

    let error = verify_undo(&receipt).unwrap_err();

    assert!(error.to_string().contains("identity mismatch"));
    assert_eq!(fs::read(&destination).unwrap(), b"changed");
    assert_eq!(fs::read(&source).unwrap(), b"payload");
}

#[test]
fn undo_verification_stops_when_move_source_reappears() {
    let directory = TestDirectory::new("undo-move-source-exists");
    let source = directory.source();
    let folder = directory.folder();
    let destination = folder.join("source.txt");
    let core = process_core();
    let plan = plan(action(MOVE_ACTION_KIND, &source, Some(&folder)));
    let approval = approve(&core, &plan);
    let report = core.api().start(approval).unwrap().wait();
    let receipt = report.actions[0]
        .output
        .as_ref()
        .unwrap()
        .undo
        .as_ref()
        .unwrap()
        .clone();
    fs::write(&source, b"new").unwrap();

    let error = verify_undo(&receipt).unwrap_err();

    assert!(error.to_string().contains("already exists"));
    assert_eq!(fs::read(&source).unwrap(), b"new");
    assert_eq!(fs::read(&destination).unwrap(), b"payload");
}

#[test]
fn existing_destinations_are_denied_before_and_after_approval() {
    let directory = TestDirectory::new("no-overwrite");
    let source = directory.source();
    let folder = directory.folder();
    let destination = folder.join("source.txt");
    fs::write(&destination, b"keep").unwrap();
    let core = process_core();
    let mut invalid = Action::new(
        "existing-destination",
        COPY_ACTION_KIND,
        Permission::new("unset", "unset"),
        "Must not overwrite",
    )
    .with_input("source", Value::Text(source.to_string_lossy().into_owned()))
    .with_input("folder", Value::Text(folder.to_string_lossy().into_owned()));
    invalid.permission = Permission::new("file.copy", "[]");
    let report = core.api().dry_run(&plan(invalid)).unwrap();
    assert!(matches!(
        &report.actions[0].decision,
        ActionDecision::Denied(issue) if issue.code == IssueCode::InvalidInput
    ));
    assert_eq!(fs::read(&destination).unwrap(), b"keep");

    fs::remove_file(&destination).unwrap();
    let plan = plan(action(COPY_ACTION_KIND, &source, Some(&folder)));
    let approval = approve(&core, &plan);
    fs::write(&destination, b"keep").unwrap();
    let error = core.api().start(approval).unwrap_err();
    assert!(error.to_string().contains("Destination already exists"));
    assert_eq!(fs::read(&destination).unwrap(), b"keep");
    assert_eq!(fs::read(&source).unwrap(), b"payload");
}

#[test]
fn every_builtin_rejects_changed_exact_permissions() {
    let directory = TestDirectory::new("permission-mismatch");
    let source = directory.source();
    let folder = directory.folder();
    let (core, launches) = fake_core();

    for (kind, folder) in [
        (COPY_ACTION_KIND, Some(folder.as_path())),
        (MOVE_ACTION_KIND, Some(folder.as_path())),
        (OPEN_ACTION_KIND, None),
    ] {
        let mut action = action(kind, &source, folder);
        action.permission = Permission::new(action.permission.capability.clone(), "[]");
        let report = core.api().dry_run(&plan(action)).unwrap();
        assert!(matches!(
            &report.actions[0].decision,
            ActionDecision::Denied(issue) if issue.code == IssueCode::PermissionMismatch
        ));
    }
    assert_eq!(launches.load(Ordering::SeqCst), 0);
}

#[cfg(windows)]
#[test]
#[ignore = "requires explicit owner opt-in and a trusted text file"]
fn owner_open_default_app() {
    let path = std::env::var("AUTOMATION_OWNER_OPEN_FILE")
        .expect("set AUTOMATION_OWNER_OPEN_FILE to a trusted plain text file");
    let source = PathBuf::from(path);
    let before = fs::read(&source).unwrap();
    let core = process_core();
    let plan = plan(action(OPEN_ACTION_KIND, &source, None));
    let ids = vec![plan.actions[0].id.clone()];
    let approval = core
        .approval_authority()
        .approve(&plan, &ids, ExplicitConsent::new("owner-manual-test"))
        .unwrap();

    let report = core.api().start(approval).unwrap().wait();

    assert_eq!(report.status, RunStatus::Succeeded, "{:?}", report.error);
    assert_eq!(fs::read(source).unwrap(), before);
}
