use automation_core::{
    Action, ActionDecision, ActionError, ActionKind, ActionOutput, ActionPolicy, ActionWorker,
    BuiltinPolicy, CancellationToken, Core, IssueCode, MemoryAuditLog, Permission, Plan, Recipe,
    RecipeError, Trigger, Value, WorkerLauncher, COPY_ACTION_KIND, MAX_RECIPE_BYTES, RECIPE_FORMAT,
    RECIPE_VERSION,
};
use std::fs;
use std::path::PathBuf;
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
        Ok(ActionOutput::default())
    }
}

struct TestDirectory {
    path: PathBuf,
}

impl TestDirectory {
    fn new() -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "automation-recipe-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self { path }
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn plan() -> (TestDirectory, Plan) {
    let directory = TestDirectory::new();
    let source = directory.path.join("source.txt");
    let folder = directory.path.join("folder");
    fs::write(&source, b"recipe").unwrap();
    fs::create_dir(&folder).unwrap();
    let mut action = Action::new(
        "copy-file",
        COPY_ACTION_KIND,
        Permission::new("unset", "unset"),
        "Copy the reviewed file",
    )
    .with_input("source", Value::Text(source.to_string_lossy().into_owned()))
    .with_input("folder", Value::Text(folder.to_string_lossy().into_owned()));
    action.permission = BuiltinPolicy.required_permission(&action).unwrap();
    let plan = Plan::new(
        "copy-example",
        "Copy example",
        Trigger::manual("manual-copy", "Manual copy"),
        vec![action],
    );
    (directory, plan)
}

fn core() -> (Core, Arc<AtomicUsize>) {
    let launches = Arc::new(AtomicUsize::new(0));
    let mut builder = Core::builder(Arc::new(MemoryAuditLog::default()));
    builder
        .register_action(
            ActionKind::from(COPY_ACTION_KIND),
            Arc::new(BuiltinPolicy),
            Arc::new(CountingLauncher {
                launches: Arc::clone(&launches),
            }),
        )
        .unwrap();
    (builder.build(), launches)
}

fn recipe() -> (TestDirectory, Recipe) {
    let (directory, plan) = plan();
    let recipe = Recipe::new(plan, "Copy one explicitly reviewed file").unwrap();
    (directory, recipe)
}

#[test]
fn recipe_round_trip_is_shareable_and_dry_run_only() {
    let (_directory, recipe) = recipe();
    let json = recipe.to_json_pretty().unwrap();
    assert!(json.contains("\"format\": \"automation-recipe\""));
    assert_eq!(recipe.format(), RECIPE_FORMAT);
    assert_eq!(recipe.version(), RECIPE_VERSION);
    let imported = Recipe::from_json(&json).unwrap();
    assert_eq!(imported.plan(), recipe.plan());
    let (core, launches) = core();

    let report = core.api().dry_run(imported.plan()).unwrap();

    assert!(report.is_executable());
    assert!(report.render_text().contains("Copy the reviewed file"));
    assert_eq!(launches.load(Ordering::SeqCst), 0);
    assert!(!core
        .audit_entries()
        .unwrap()
        .iter()
        .any(|entry| entry.event == automation_core::AuditEvent::RunStarted));
}

#[test]
fn recipe_rejects_wrong_format_version_and_unknown_envelope_fields() {
    let (_directory, recipe) = recipe();
    let json = recipe.to_json_pretty().unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value["format"] = serde_json::Value::String("other".to_owned());
    assert!(matches!(
        Recipe::from_json(&value.to_string()),
        Err(RecipeError::InvalidFormat)
    ));

    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value["version"] = serde_json::Value::from(99);
    assert!(matches!(
        Recipe::from_json(&value.to_string()),
        Err(RecipeError::UnsupportedVersion(99))
    ));

    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value["approval"] = serde_json::Value::String("forged".to_owned());
    assert!(matches!(
        Recipe::from_json(&value.to_string()),
        Err(RecipeError::InvalidJson(_))
    ));
}

#[test]
fn recipe_rejects_invalid_descriptions_and_oversized_input() {
    let (_directory, plan) = plan();
    assert!(matches!(
        Recipe::new(plan, " "),
        Err(RecipeError::InvalidDescription)
    ));
    let oversized = "x".repeat(MAX_RECIPE_BYTES + 1);
    assert!(matches!(
        Recipe::from_json(&oversized),
        Err(RecipeError::TooLarge)
    ));
}

#[test]
fn imported_permission_tampering_is_denied_without_execution() {
    let (_directory, recipe) = recipe();
    let json = recipe.to_json_pretty().unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value["plan"]["actions"][0]["permission"]["resource"] =
        serde_json::Value::String("[]".to_owned());
    let imported = Recipe::from_json(&value.to_string()).unwrap();
    let (core, launches) = core();

    let report = core.api().dry_run(imported.plan()).unwrap();

    assert!(!report.is_executable());
    assert!(matches!(
        &report.actions[0].decision,
        ActionDecision::Denied(issue) if issue.code == IssueCode::PermissionMismatch
    ));
    assert_eq!(launches.load(Ordering::SeqCst), 0);
}
