use automation_core::ideas::EXAMPLE_ACTION_KINDS;
use automation_core::{
    Action, ActionError, ActionKind, ActionOutput, ActionWorker, AutomationApi, CancellationToken,
    Core, Ed25519RecipeSigner, Ed25519RecipeVerifier, EmergencyStopReset, JarvisCoreAdapter,
    MemoryAuditLog, PlanApprover, Recipe, RecipeLibrary, RecipeLibraryError, RecipeSignature,
    RecipeSignatureStatus, RecipeSigner, RiskLabel, SignedRecipe, WorkerLauncher,
    UNSIGNED_RECIPE_WARNING,
};
use ed25519_dalek::SigningKey;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

static_assertions::assert_not_impl_any!(
    RecipeLibrary: AutomationApi,
    PlanApprover,
    EmergencyStopReset
);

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
            "automation-library-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self { path }
    }

    fn copy_examples(&self) {
        for entry in fs::read_dir(examples()).unwrap() {
            let entry = entry.unwrap();
            fs::copy(entry.path(), self.path.join(entry.file_name())).unwrap();
        }
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/recipes")
}

fn core() -> (Core, Arc<AtomicUsize>) {
    let launches = Arc::new(AtomicUsize::new(0));
    let mut builder = Core::builder(Arc::new(MemoryAuditLog::default()));
    for kind in EXAMPLE_ACTION_KINDS {
        builder
            .register_action(
                ActionKind::from(*kind),
                Arc::new(automation_core::ideas::IdeaPolicy),
                Arc::new(CountingLauncher {
                    launches: Arc::clone(&launches),
                }),
            )
            .unwrap();
    }
    (builder.build(), launches)
}

#[test]
fn five_examples_import_with_exact_permissions_risks_and_read_aloud_dry_runs() {
    let library = RecipeLibrary::load(examples()).unwrap();
    assert_eq!(library.manifest().recipes.len(), 5);
    let (core, launches) = core();
    let adapter = JarvisCoreAdapter::new(core.api());

    let imported = library.import_all(&adapter, None).unwrap();

    assert_eq!(imported.recipes.len(), 5);
    let names = imported
        .recipes
        .iter()
        .map(|recipe| recipe.entry.name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        vec![
            "Rename by date",
            "Sort downloads",
            "Copy to backup",
            "Archive old files",
            "Open project folders"
        ]
    );
    assert!(imported
        .recipes
        .iter()
        .any(|recipe| recipe.entry.risk == RiskLabel::Low));
    assert!(imported
        .recipes
        .iter()
        .any(|recipe| recipe.entry.risk == RiskLabel::Medium));
    assert!(imported
        .recipes
        .iter()
        .any(|recipe| recipe.entry.risk == RiskLabel::High));
    for recipe in imported.recipes {
        assert!(recipe.dry_run.is_executable());
        assert_eq!(recipe.signature, RecipeSignatureStatus::Unsigned);
        assert!(recipe.summary.read_aloud.contains(&recipe.entry.name));
        assert!(recipe.summary.read_aloud.contains("No action has run"));
        assert!(recipe
            .summary
            .read_aloud
            .contains("JARVIS cannot approve or execute"));
        assert!(recipe
            .summary
            .read_aloud
            .contains(recipe.entry.required_permissions[0].capability.as_str()));
        assert!(recipe
            .summary
            .warnings
            .contains(&UNSIGNED_RECIPE_WARNING.to_owned()));
        assert!(!recipe.summary.action_lines[0].is_empty());
    }
    assert_eq!(launches.load(Ordering::SeqCst), 0);
    assert!(!core
        .audit_entries()
        .unwrap()
        .iter()
        .any(|entry| entry.event == automation_core::AuditEvent::RunStarted));
}

#[test]
fn library_rejects_manifest_permission_drift_and_unsafe_paths() {
    let directory = TestDirectory::new();
    directory.copy_examples();
    let manifest_path = directory.path.join("library.json");
    let mut manifest: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&manifest_path).unwrap()).unwrap();
    manifest["recipes"][0]["required_permissions"][0]["capability"] =
        serde_json::Value::String("escalated.everything".to_owned());
    fs::write(
        &manifest_path,
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
    let library = RecipeLibrary::load(&directory.path).unwrap();
    let (core, launches) = core();
    let adapter = JarvisCoreAdapter::new(core.api());
    assert!(matches!(
        library.import_all(&adapter, None),
        Err(RecipeLibraryError::PermissionMismatch(_))
    ));

    manifest["recipes"][0]["required_permissions"][0]["capability"] =
        serde_json::Value::String("example.file.rename".to_owned());
    manifest["recipes"][0]["file"] = serde_json::Value::String("../secret.json".to_owned());
    fs::write(
        &manifest_path,
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
    assert!(matches!(
        RecipeLibrary::load(&directory.path),
        Err(RecipeLibraryError::InvalidManifest(_))
    ));
    assert_eq!(launches.load(Ordering::SeqCst), 0);
}

#[test]
fn ed25519_signatures_verify_canonical_recipes_and_reject_tampering() {
    let library = RecipeLibrary::load(examples()).unwrap();
    let entry = &library.manifest().recipes[0];
    let recipe =
        Recipe::from_json(&fs::read_to_string(examples().join(&entry.file)).unwrap()).unwrap();
    let signing_key = SigningKey::from_bytes(&[7_u8; 32]);
    let signer = Ed25519RecipeSigner::new("test-key", signing_key.clone()).unwrap();
    let verifier = Ed25519RecipeVerifier::new("test-key", signing_key.verifying_key()).unwrap();
    let signature = RecipeSignature {
        key_id: signer.key_id().to_owned(),
        signature: signer.sign(&recipe.canonical_bytes().unwrap()).unwrap(),
    };
    let signed = SignedRecipe::new(recipe, signature);

    let verified = signed.verify(&verifier).unwrap();
    assert_eq!(verified.key_id, "test-key");
    assert_eq!(verified.recipe_id.len(), 64);

    let mut tampered = serde_json::to_value(&signed).unwrap();
    tampered["recipe"]["description"] =
        serde_json::Value::String("Tampered after signing".to_owned());
    let tampered: SignedRecipe = serde_json::from_value(tampered).unwrap();
    assert!(tampered.verify(&verifier).is_err());

    let mut unknown_envelope = serde_json::to_value(&signed).unwrap();
    unknown_envelope["unexpected"] = serde_json::Value::Bool(true);
    assert!(SignedRecipe::from_json(&unknown_envelope.to_string()).is_err());
    let mut unknown_plan = serde_json::to_value(&signed).unwrap();
    unknown_plan["recipe"]["plan"]["unexpected"] = serde_json::Value::Bool(true);
    assert!(SignedRecipe::from_json(&unknown_plan.to_string()).is_err());
}

#[test]
fn signed_library_import_is_verified_but_still_only_dry_run() {
    let directory = TestDirectory::new();
    directory.copy_examples();
    let source = RecipeLibrary::load(examples()).unwrap();
    let entry = source.manifest().recipes[0].clone();
    let recipe_path = directory.path.join(&entry.file);
    let recipe = Recipe::from_json(&fs::read_to_string(&recipe_path).unwrap()).unwrap();
    let signing_key = SigningKey::from_bytes(&[9_u8; 32]);
    let signer = Ed25519RecipeSigner::new("library-test-key", signing_key.clone()).unwrap();
    let verifier =
        Ed25519RecipeVerifier::new("library-test-key", signing_key.verifying_key()).unwrap();
    let signature = RecipeSignature {
        key_id: signer.key_id().to_owned(),
        signature: signer.sign(&recipe.canonical_bytes().unwrap()).unwrap(),
    };
    let manifest_path = directory.path.join("library.json");
    let mut manifest: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&manifest_path).unwrap()).unwrap();
    manifest["recipes"][0]["signature"] = serde_json::to_value(signature).unwrap();
    fs::write(
        &manifest_path,
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
    let library = RecipeLibrary::load(&directory.path).unwrap();
    let (core, launches) = core();
    let adapter = JarvisCoreAdapter::new(core.api());

    let imported = library.import_all(&adapter, Some(&verifier)).unwrap();

    assert!(matches!(
        imported.recipes[0].signature,
        RecipeSignatureStatus::Verified { .. }
    ));
    assert!(imported.recipes[0]
        .summary
        .read_aloud
        .contains("signer identity only, not safety or approval"));
    assert_eq!(
        imported.recipes[1].signature,
        RecipeSignatureStatus::Unsigned
    );
    assert!(imported
        .recipes
        .iter()
        .all(|recipe| recipe.dry_run.is_executable()));
    assert_eq!(launches.load(Ordering::SeqCst), 0);

    let mut tampered: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&recipe_path).unwrap()).unwrap();
    tampered["plan"]["name"] = serde_json::Value::String("Tampered".to_owned());
    fs::write(&recipe_path, serde_json::to_vec_pretty(&tampered).unwrap()).unwrap();
    assert!(library.import_all(&adapter, Some(&verifier)).is_err());
    assert_eq!(launches.load(Ordering::SeqCst), 0);
}
