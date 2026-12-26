//! Setup against an in-memory machine with failure injection, and against
//! the real Updater for signatures and layout. Keys and releases are made at
//! runtime; nothing binary is stored in Git.

use ed25519_dalek::{Signer, SigningKey};
use rand_core::{OsRng, RngCore};
use semver::Version;
use setup::*;
use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use updater_core::{ReleaseFile, ReleaseManifest, SignedRelease, MANIFEST_FORMAT};

const UNINSTALL: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\LyfeOS";
const NOTIFICATIONS: &str = "Software\\Classes\\AppUserModelId\\LyfeOS.Notifications";
const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

const CATALOGUE: &str = r#"{"format":"lyfeos-catalogue-v1","components":[
 {"id":"setup","name":"Setup","exe":"bin/setup.exe"},
 {"id":"storage","name":"Storage","exe":"bin/storage.exe"},
 {"id":"search","name":"Search","depends":["storage"],"exe":"bin/search.exe"},
 {"id":"explorer","name":"Explorer","depends":["storage"],"exe":"bin/explorer.exe","features":[
   {"id":"context-menu","label":"Open in Explorer","kind":{"context_menu":{"targets":["Directory","Directory\\Background"]}}},
   {"id":"open-with","label":"Open with Explorer","kind":{"open_with":{"extensions":[".zip"]}}},
   {"id":"startup","label":"Start with Windows","kind":"startup"}]}
]}"#;

/// Real signature checks; `inspect` is faked because the machine is in memory
/// (`updater_layout_is_compatible` runs the real one on disk).
struct TestReleases {
    inner: UpdaterReleases,
    inspect_fails: Cell<bool>,
}

impl Releases for TestReleases {
    fn verify(&self, envelope: &[u8], application: &str) -> Result<ReleaseInfo, String> {
        self.inner.verify(envelope, application)
    }
    fn inspect(&self, _root: &Path, _app: &str) -> Result<String, String> {
        if self.inspect_fails.get() {
            Err("payload hash mismatch".to_owned())
        } else {
            Ok("1.0.0".to_owned())
        }
    }
}

/// The pack script joins these files into the real catalogue.
#[test]
fn app_component_files_form_a_valid_catalogue() {
    let apps = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut components =
        vec![serde_json::json!({"id":"setup","name":"Setup","exe":"bin/setup.exe"})];
    for entry in std::fs::read_dir(apps).unwrap() {
        let dir = entry.unwrap().path();
        let Ok(bytes) = std::fs::read(dir.join("setup-component.json")) else {
            continue;
        };
        let component: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(component["id"], dir.file_name().unwrap().to_str().unwrap());
        components.push(component);
    }
    assert!(components.len() > 10);
    let text = serde_json::json!({"format": "lyfeos-catalogue-v1", "components": components});
    Catalogue::from_json(text.to_string().as_bytes()).unwrap();
}

fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn envelope(key: &SigningKey, app: &str, files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    envelope_v(key, app, "1.0.0", files)
}

fn envelope_v(key: &SigningKey, app: &str, version: &str, files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut files: Vec<ReleaseFile> = files
        .iter()
        .map(|(path, bytes)| ReleaseFile {
            path: (*path).to_owned(),
            url: format!("https://releases.example.test/{app}/{path}"),
            size: bytes.len() as u64,
            sha256: sha(bytes),
        })
        .collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let manifest = ReleaseManifest {
        format: MANIFEST_FORMAT.to_owned(),
        application: app.to_owned(),
        version: Version::parse(version).unwrap(),
        files,
    };
    let signature = hex::encode(key.sign(&serde_json::to_vec(&manifest).unwrap()).to_bytes());
    serde_json::to_vec(&SignedRelease {
        manifest,
        signature,
    })
    .unwrap()
}

fn bundle() -> PathBuf {
    PathBuf::from("/media/bundle")
}

fn paths() -> Paths {
    Paths {
        root: PathBuf::from("/u/Local/Programs/LyfeOS"),
        start_menu: PathBuf::from("/u/Roaming/Start Menu/Programs/LyfeOS"),
    }
}

fn add_release(host: &mut FakeHost, key: &SigningKey, app: &str, files: Vec<(&str, Vec<u8>)>) {
    let dir = bundle().join(app);
    host.write_new(&dir.join("release.json"), &envelope(key, app, &files))
        .unwrap();
    for (path, bytes) in files {
        host.write_new(&dir.join("payload").join(path), &bytes)
            .unwrap();
    }
}

fn fixture() -> (Setup<FakeHost, TestReleases>, Catalogue) {
    let (setup, cat, _) = fixture_with_key();
    (setup, cat)
}

fn fixture_with_key() -> (Setup<FakeHost, TestReleases>, Catalogue, SigningKey) {
    let mut secret = [0u8; 32];
    OsRng.fill_bytes(&mut secret);
    let key = SigningKey::from_bytes(&secret);
    let mut host = FakeHost::default();
    // Always there on Windows; the `Programs` folders below them may not be.
    host.create_dir_all(Path::new("/u/Local")).unwrap();
    host.create_dir_all(Path::new("/u/Roaming/Start Menu"))
        .unwrap();
    add_release(
        &mut host,
        &key,
        "setup",
        vec![
            ("bin/launch.exe", b"launcher".to_vec()),
            ("bin/setup.exe", b"setup".to_vec()),
            ("catalogue.json", CATALOGUE.as_bytes().to_vec()),
        ],
    );
    add_release(
        &mut host,
        &key,
        "storage",
        vec![("bin/storage.exe", b"storage".to_vec())],
    );
    add_release(
        &mut host,
        &key,
        "search",
        vec![("bin/search.exe", b"search".to_vec())],
    );
    add_release(
        &mut host,
        &key,
        "explorer",
        vec![
            ("bin/explorer.exe", b"explorer".to_vec()),
            ("res/icons.dat", vec![7u8; 4096]),
        ],
    );
    let releases = TestReleases {
        inner: UpdaterReleases::new(key.verifying_key()),
        inspect_fails: Cell::new(false),
    };
    let setup = Setup::new(host, releases, paths());
    let catalogue = setup.load_catalogue(&bundle()).unwrap();
    (setup, catalogue, key)
}

fn install(setup: &mut Setup<FakeHost, TestReleases>, cat: &Catalogue, ids: &[&str]) -> Report {
    let plan = setup.plan_install(cat, &bundle(), ids).unwrap();
    setup.apply(&plan, &plan.hash()).unwrap()
}

fn names(setup: &Setup<FakeHost, TestReleases>) -> Vec<String> {
    setup
        .installed()
        .unwrap()
        .into_iter()
        .map(|i| i.name)
        .collect()
}

/// Nothing of ours left outside the bundle and kept user data.
fn assert_clean(host: &FakeHost) {
    let root = paths().root;
    let leftovers: Vec<_> = host
        .files
        .keys()
        .chain(host.dirs.iter())
        .filter(|p| p.starts_with(&root) || p.starts_with(paths().start_menu))
        .collect();
    assert!(leftovers.is_empty(), "left behind: {leftovers:?}");
    assert!(
        host.registry.is_empty(),
        "registry left behind: {:?}",
        host.registry
    );
}

#[test]
fn resolves_dependencies_with_setup_first() {
    let (_, cat) = fixture();
    let ids: Vec<_> = cat
        .resolve(&["explorer", "search"])
        .unwrap()
        .iter()
        .map(|c| c.id.as_str())
        .collect();
    assert_eq!(ids, ["setup", "storage", "explorer", "search"]);
    assert_eq!(
        cat.resolve(&["nope"]),
        Err(SetupError::UnknownComponent("nope".into()))
    );
}

#[test]
fn rejects_cycles_and_bad_catalogues() {
    let cycle = CATALOGUE.replace(
        r#""name":"Storage","#,
        r#""name":"Storage","depends":["search"],"#,
    );
    assert!(matches!(
        Catalogue::from_json(cycle.as_bytes()),
        Err(SetupError::DependencyCycle(_))
    ));
    let missing = CATALOGUE.replace(
        r#"["storage"],"exe":"bin/search.exe""#,
        r#"["ghost"],"exe":"bin/search.exe""#,
    );
    assert_eq!(
        Catalogue::from_json(missing.as_bytes()),
        Err(SetupError::UnknownComponent("ghost".into()))
    );
    let traversal = CATALOGUE.replace("bin/storage.exe", "../storage.exe");
    assert!(matches!(
        Catalogue::from_json(traversal.as_bytes()),
        Err(SetupError::Catalogue(_))
    ));
    let hijack = CATALOGUE.replace(r#"[".zip"]"#, r#"["zip\\shell"]"#);
    assert!(matches!(
        Catalogue::from_json(hijack.as_bytes()),
        Err(SetupError::Catalogue(_))
    ));
}

#[test]
fn install_is_planned_confirmed_and_verified() {
    let (mut setup, cat) = fixture();
    let plan = setup.plan_install(&cat, &bundle(), &["explorer"]).unwrap();
    let units: Vec<_> = plan.units.iter().map(|u| u.name.as_str()).collect();
    assert_eq!(units, ["setup", "storage", "explorer"]);
    assert!(plan.bytes > 4096);

    // Planning wrote nothing.
    assert!(!setup.host.exists(&paths().root));
    assert_eq!(setup.apply(&plan, "yes"), Err(SetupError::PlanNotConfirmed));
    let other = setup.plan_install(&cat, &bundle(), &["search"]).unwrap();
    assert_eq!(
        setup.apply(&plan, &other.hash()),
        Err(SetupError::PlanNotConfirmed)
    );

    let report = setup.apply(&plan, &plan.hash()).unwrap();
    assert!(report.ok(), "{report:?}");
    assert_eq!(names(&setup), ["explorer", "setup", "storage"]);

    let host = &setup.host;
    let app = paths().app_root("explorer");
    assert!(host
        .read(&app.join("current.json"))
        .unwrap()
        .starts_with(b"{\"format\":\"app-current-v1\""));
    // Shortcuts point at the stable launcher, not at a release folder.
    let lnk = host.read(&paths().start_menu.join("Explorer.lnk")).unwrap();
    assert_eq!(lnk, app.join("launch.exe").to_string_lossy().as_bytes());
    let config = host.read(&app.join("launch.json")).unwrap();
    assert_eq!(config, br#"{"exe":"bin/explorer.exe"}"#);
    // The shortcut takes its picture from here.
    let logo = host.read(&app.join("logo.ico")).unwrap();
    assert_eq!(logo, design_tokens::ui::IconKind::Explorer.ico());
    assert_eq!(
        host.reg_get(UNINSTALL, "DisplayName").unwrap(),
        Some(RegValue::Sz("LyfeOS".into()))
    );
    // Shell integration is off by default.
    assert!(
        host.registry
            .keys()
            .all(|k| k == UNINSTALL || k == NOTIFICATIONS),
        "{:?}",
        host.registry.keys()
    );

    // Installing again plans nothing.
    assert!(setup
        .plan_install(&cat, &bundle(), &["explorer"])
        .unwrap()
        .units
        .is_empty());
}

#[test]
fn updater_layout_is_compatible() {
    let (mut setup, cat) = fixture();
    assert!(install(&mut setup, &cat, &["explorer"]).ok());
    let dir = tempfile::tempdir().unwrap();
    for (path, bytes) in &setup.host.files {
        if let Ok(rel) = path.strip_prefix(&paths().root) {
            let out = dir.path().join(rel);
            std::fs::create_dir_all(out.parent().unwrap()).unwrap();
            std::fs::write(out, bytes).unwrap();
        }
    }
    // The real Updater re-verifies signature, file set, sizes and hashes,
    // and ignores the launcher files next to current.json.
    let app = dir.path().join("explorer");
    let version = setup.releases.inner.inspect(&app, "explorer").unwrap();
    assert_eq!(version, "1.0.0");
    // The real launcher finds the active release's executable.
    let exe = setup_launcher::resolve(&app).unwrap();
    assert_eq!(std::fs::read(exe).unwrap(), b"explorer");
    assert_eq!(std::fs::read(app.join("launch.exe")).unwrap(), b"launcher");
}

#[test]
fn features_toggle_independently_and_restore_previous_values() {
    let (mut setup, cat) = fixture();
    assert!(install(&mut setup, &cat, &["explorer"]).ok());
    let verb = "LyfeOS.explorer.startup";
    setup
        .host
        .reg_set(RUN, verb, &RegValue::Sz("old".into()))
        .unwrap();

    let plan = setup
        .plan_features(&cat, "explorer", &["context-menu", "startup"], &[])
        .unwrap();
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
    let key =
        "Software\\Classes\\Directory\\Background\\shell\\LyfeOS.explorer.context-menu\\command";
    let Some(RegValue::Sz(cmd)) = setup.host.reg_get(key, "").unwrap() else {
        panic!()
    };
    assert!(cmd.ends_with("launch.exe\" \"%V\""), "{cmd}");

    let plan = setup
        .plan_features(&cat, "explorer", &[], &["context-menu"])
        .unwrap();
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
    assert!(
        !setup
            .host
            .registry
            .keys()
            .any(|k| k.contains("context-menu")),
        "{:?}",
        setup.host.registry
    );
    assert!(setup.host.reg_get(RUN, verb).unwrap().is_some());

    let plan = setup
        .plan_features(&cat, "explorer", &[], &["startup"])
        .unwrap();
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
    assert_eq!(
        setup.host.reg_get(RUN, verb).unwrap(),
        Some(RegValue::Sz("old".into()))
    );
    assert!(matches!(
        setup.plan_features(&cat, "explorer", &["nope"], &[]),
        Err(SetupError::UnknownFeature { .. })
    ));
}

#[test]
fn uninstall_respects_dependencies_and_keeps_data() {
    let (mut setup, cat) = fixture();
    assert!(install(&mut setup, &cat, &["explorer", "search"]).ok());
    let plan = setup
        .plan_features(&cat, "explorer", &["open-with"], &[])
        .unwrap();
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());

    assert!(matches!(
        setup.plan_uninstall(&cat, &["storage"], false),
        Err(SetupError::DependencyInUse { .. })
    ));
    assert!(matches!(
        setup.plan_uninstall(&cat, &["setup"], false),
        Err(SetupError::DependencyInUse { .. })
    ));

    let app = paths().app_root("explorer");
    setup
        .host
        .write_new(&app.join("data/notes.txt"), b"mine")
        .unwrap();
    // A later release the Updater added after install.
    setup
        .host
        .write_new(&app.join("releases/abc/payload/bin/explorer.exe"), b"v2")
        .unwrap();

    let plan = setup.plan_uninstall(&cat, &["explorer"], false).unwrap();
    let units: Vec<_> = plan.units.iter().map(|u| u.name.as_str()).collect();
    assert_eq!(units, ["explorer.open-with", "explorer"]);
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
    assert_eq!(
        setup.host.read(&app.join("data/notes.txt")).unwrap(),
        b"mine"
    );
    assert!(!setup.host.exists(&app.join("releases")));
    assert!(!setup
        .host
        .registry
        .keys()
        .any(|k| k.contains("Classes") && k != NOTIFICATIONS));

    // Everything, with data.
    let plan = setup
        .plan_uninstall(&cat, &["setup", "storage", "search"], true)
        .unwrap();
    assert_eq!(plan.units.last().unwrap().name, "setup");
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
    // Only Explorer's data is left: it was kept when Explorer alone was removed.
    let files: Vec<_> = setup
        .host
        .files
        .keys()
        .filter(|p| p.starts_with(paths().root))
        .collect();
    assert_eq!(files, [&app.join("data/notes.txt")]);
    assert!(setup.host.registry.is_empty());
    assert!(!setup.host.exists(&paths().start_menu));
}

#[test]
fn disk_full_rolls_everything_back() {
    let (mut setup, cat) = fixture();
    let plan = setup.plan_install(&cat, &bundle(), &["explorer"]).unwrap();
    setup.host.disk_budget = Some(plan.bytes - 1);
    let report = setup.apply(&plan, &plan.hash()).unwrap();
    assert!(!report.ok());
    assert!(
        report.problems.iter().any(|p| p.contains("disk full")),
        "{report:?}"
    );
    assert_eq!(report.rolled_back, ["explorer", "storage", "setup"]);
    assert_clean(&setup.host);
}

#[test]
fn not_enough_space_is_refused_before_writing() {
    let (mut setup, cat) = fixture();
    setup.host.free = Some(10);
    assert!(matches!(
        setup.plan_install(&cat, &bundle(), &["explorer"]),
        Err(SetupError::NotEnoughSpace { .. })
    ));
}

#[test]
fn registry_refusal_rolls_back() {
    let (mut setup, cat) = fixture();
    setup.host.denied_keys.insert(UNINSTALL.to_owned());
    let report = install(&mut setup, &cat, &["storage"]);
    assert_eq!(report.rolled_back, ["setup"]);
    setup.host.denied_keys.clear();
    assert_clean(&setup.host);
}

#[test]
fn failed_updater_check_rolls_back() {
    let (mut setup, cat) = fixture();
    setup.releases.inspect_fails.set(true);
    let report = install(&mut setup, &cat, &["storage"]);
    assert!(
        report
            .problems
            .iter()
            .any(|p| p.contains("Updater check failed")),
        "{report:?}"
    );
    assert_clean(&setup.host);
}

#[test]
fn locked_file_blocks_uninstall_until_retried() {
    let (mut setup, cat) = fixture();
    assert!(install(&mut setup, &cat, &["storage"]).ok());
    let exe = setup
        .host
        .files
        .keys()
        .find(|p| p.ends_with("bin/storage.exe") && p.starts_with(paths().root))
        .unwrap()
        .clone();
    setup.host.locked.insert(exe.clone());
    let plan = setup.plan_uninstall(&cat, &["storage"], false).unwrap();
    let report = setup.apply(&plan, &plan.hash()).unwrap();
    assert!(
        report.problems.iter().any(|p| p.contains("in use")),
        "{report:?}"
    );
    assert!(setup
        .installed()
        .unwrap()
        .iter()
        .any(|i| i.name == "storage" && !i.complete));
    assert!(matches!(
        setup.plan_install(&cat, &bundle(), &["search"]),
        Err(SetupError::NeedsRecovery(_))
    ));

    setup.host.locked.clear();
    let report = setup.recover();
    assert!(report.ok(), "{report:?}");
    assert!(!setup.host.exists(&exe));
    assert_eq!(names(&setup), ["setup"]);
}

#[test]
fn power_loss_mid_install_recovers_to_clean() {
    for writes in 0..12 {
        let (mut setup, cat) = fixture();
        setup.host.crash_after_writes = Some(writes);
        let report = install(&mut setup, &cat, &["explorer"]);
        assert!(!report.ok());
        // Reboot.
        setup.host.crashed = false;
        setup.host.crash_after_writes = None;
        assert!(matches!(
            setup.plan_install(&cat, &bundle(), &["explorer"]),
            Err(SetupError::NeedsRecovery(_))
        ));
        let report = setup.recover();
        assert!(report.ok(), "{report:?}");
        assert_clean(&setup.host);
        assert!(install(&mut setup, &cat, &["explorer"]).ok());
    }
}

#[test]
fn torn_journal_line_is_ignored_but_corruption_is_refused() {
    let (mut setup, cat) = fixture();
    setup.host.crash_after_writes = Some(2);
    install(&mut setup, &cat, &["storage"]);
    setup.host.crashed = false;
    setup.host.crash_after_writes = None;
    let journal = paths().root.join(".setup/journals/setup.jsonl");
    setup
        .host
        .files
        .get_mut(&journal)
        .unwrap()
        .extend_from_slice(b"{\"record\":\"inte");
    assert!(setup.recover().ok());
    assert_clean(&setup.host);

    assert!(install(&mut setup, &cat, &["storage"]).ok());
    let journal = paths().root.join(".setup/journals/storage.jsonl");
    let bytes = setup.host.files.get_mut(&journal).unwrap();
    bytes.splice(0..0, b"garbage\n".iter().copied());
    assert!(matches!(
        setup.installed(),
        Err(SetupError::JournalCorrupt { .. })
    ));
}

#[test]
fn missing_launcher_is_refused() {
    let (mut setup, cat) = fixture();
    let mut secret = [0u8; 32];
    OsRng.fill_bytes(&mut secret);
    let key = SigningKey::from_bytes(&secret);
    setup.releases.inner = UpdaterReleases::new(key.verifying_key());
    for app in ["setup", "storage"] {
        setup.host.remove_tree(&bundle().join(app)).unwrap();
    }
    add_release(
        &mut setup.host,
        &key,
        "setup",
        vec![("bin/setup.exe", b"setup".to_vec())],
    );
    add_release(
        &mut setup.host,
        &key,
        "storage",
        vec![("bin/storage.exe", b"storage".to_vec())],
    );
    let err = setup
        .plan_install(&cat, &bundle(), &["storage"])
        .unwrap_err();
    assert!(err.to_string().contains("bin/launch.exe"), "{err}");
}

#[test]
fn files_people_add_are_kept_unless_they_ask() {
    let (mut setup, cat) = fixture();
    let app = paths().app_root("storage");
    let theirs = app.join("my-build/storage.exe");
    setup.host.write_new(&theirs, b"own build").unwrap();
    // Their files do not block an install, and survive the uninstall.
    assert!(install(&mut setup, &cat, &["storage"]).ok());
    setup
        .host
        .write_new(&app.join("data/notes.txt"), b"mine")
        .unwrap();
    let plan = setup.plan_uninstall(&cat, &["storage"], false).unwrap();
    assert_eq!(
        setup.kept_files(&plan),
        [app.join("data"), app.join("my-build")]
    );
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
    assert_eq!(setup.host.read(&theirs).unwrap(), b"own build");
    assert_eq!(setup.host.list_dir(&app).unwrap(), ["data", "my-build"]);

    // Reinstall over them, then remove the folder with everything in it.
    assert!(install(&mut setup, &cat, &["storage"]).ok());
    let plan = setup.plan_uninstall(&cat, &["storage"], true).unwrap();
    assert!(plan.describe()[0].contains("everything in it"));
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
    assert!(!setup.host.exists(&app));

    // Files of ours left from an earlier install are refused, never adopted.
    setup
        .host
        .write_new(&app.join("releases/old/release.json"), b"?")
        .unwrap();
    let err = setup
        .plan_install(&cat, &bundle(), &["storage"])
        .unwrap_err();
    assert!(matches!(err, SetupError::Unsafe(_)), "{err}");
    // Appearing between plan and apply: refused there too, and left alone.
    setup.host.remove_tree(&app).unwrap();
    let plan = setup.plan_install(&cat, &bundle(), &["storage"]).unwrap();
    setup
        .host
        .write_new(&app.join("releases/old/release.json"), b"?")
        .unwrap();
    let report = setup.apply(&plan, &plan.hash()).unwrap();
    assert!(!report.ok());
    assert_eq!(
        setup
            .host
            .read(&app.join("releases/old/release.json"))
            .unwrap(),
        b"?"
    );
    assert_eq!(names(&setup), ["setup"]);
}

type Snapshot = (Vec<PathBuf>, Vec<PathBuf>, Vec<(String, Vec<String>)>);

/// Every file, folder and registry value, to diff before and after.
fn snapshot(host: &FakeHost) -> Snapshot {
    (
        host.files.keys().cloned().collect(),
        host.dirs.iter().cloned().collect(),
        host.registry
            .iter()
            .map(|(k, v)| (k.clone(), v.keys().cloned().collect()))
            .collect(),
    )
}

#[test]
fn leftovers_check_install_and_uninstall_leave_nothing() {
    let (mut setup, cat) = fixture();
    // Values that were there before us must survive.
    let run = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    setup
        .host
        .reg_set(run, "Other", &RegValue::Sz("x".into()))
        .unwrap();
    let before = snapshot(&setup.host);

    // Full install, every feature, an update and Updater temp files, then remove all.
    assert!(install(&mut setup, &cat, &["explorer", "search"]).ok());
    for (c, f) in [
        ("explorer", "open-with"),
        ("explorer", "context-menu"),
        ("explorer", "startup"),
    ] {
        if let Ok(plan) = setup.plan_features(&cat, c, &[f], &[]) {
            assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
        }
    }
    let app = paths().app_root("explorer");
    for leftover in [
        "releases/abc/payload/bin/explorer.exe",
        "staging/x/part",
        ".current-1-2.tmp",
    ] {
        setup.host.write_new(&app.join(leftover), b"u").unwrap();
    }
    let all = names(&setup);
    let all: Vec<&str> = all
        .iter()
        .map(|n| n.as_str())
        .filter(|n| !n.contains('.'))
        .collect();
    let plan = setup.plan_uninstall(&cat, &all, false).unwrap();
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
    assert_eq!(snapshot(&setup.host), before);

    // Failed install (disk full) and cancelled install: same.
    let plan = setup.plan_install(&cat, &bundle(), &["explorer"]).unwrap();
    setup.host.disk_budget = Some(plan.bytes / 2);
    assert!(!setup.apply(&plan, &plan.hash()).unwrap().ok());
    setup.host.disk_budget = None;
    assert_eq!(snapshot(&setup.host), before);
    for stop_at in [1, 5, 12] {
        let plan = setup.plan_install(&cat, &bundle(), &["explorer"]).unwrap();
        let report = setup
            .apply_with(&plan, &plan.hash(), &mut |p| {
                p.phase != Phase::Installing || p.done < stop_at
            })
            .unwrap();
        assert!(report.cancelled && report.problems.is_empty(), "{report:?}");
        assert_eq!(snapshot(&setup.host), before, "cancelled at step {stop_at}");
    }
}

#[test]
fn plans_are_rechecked_against_what_is_installed() {
    let (mut setup, cat) = fixture();
    assert!(install(&mut setup, &cat, &["explorer"]).ok());
    let features = setup
        .plan_features(&cat, "explorer", &["startup"], &[])
        .unwrap();
    let search = setup.plan_install(&cat, &bundle(), &["search"]).unwrap();
    let plan = setup
        .plan_uninstall(&cat, &["explorer", "storage"], false)
        .unwrap();
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
    for stale in [features, search] {
        let err = setup.apply(&stale, &stale.hash()).unwrap_err();
        assert!(matches!(err, SetupError::StalePlan(_)), "{err}");
    }
    assert_eq!(names(&setup), ["setup"]);
}

#[test]
fn components_dropped_from_a_newer_catalogue_can_still_be_removed() {
    let (mut setup, cat) = fixture();
    assert!(install(&mut setup, &cat, &["explorer"]).ok());
    let plan = setup
        .plan_features(&cat, "explorer", &["startup"], &[])
        .unwrap();
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
    let mut newer = cat.clone();
    newer.components.retain(|c| c.id != "explorer");
    let plan = setup
        .plan_features(&newer, "explorer", &[], &["startup"])
        .unwrap();
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
    let plan = setup.plan_uninstall(&newer, &["explorer"], false).unwrap();
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
    assert_eq!(names(&setup), ["setup", "storage"]);
}

#[test]
fn power_loss_mid_uninstall_is_finished_by_recover() {
    for deletes in 0..12 {
        let (mut setup, cat) = fixture();
        assert!(install(&mut setup, &cat, &["explorer"]).ok());
        let plan = setup
            .plan_uninstall(&cat, &["setup", "storage", "explorer"], false)
            .unwrap();
        setup.host.crash_after_writes = Some(deletes);
        setup.apply(&plan, &plan.hash()).unwrap();
        // Reboot.
        setup.host.crashed = false;
        setup.host.crash_after_writes = None;
        let report = setup.recover();
        assert!(report.ok(), "{deletes}: {report:?}");
        // Whatever is left is complete, and removing it again works.
        let left = setup.installed().unwrap();
        assert!(left.iter().all(|i| i.complete), "{left:?}");
        let ids: Vec<&str> = left.iter().map(|i| i.name.as_str()).collect();
        if !ids.is_empty() {
            let plan = setup.plan_uninstall(&cat, &ids, false).unwrap();
            assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
        }
        assert_clean(&setup.host);
    }
}

#[test]
fn torn_line_then_failed_removal_stays_readable() {
    let (mut setup, cat) = fixture();
    assert!(install(&mut setup, &cat, &["storage"]).ok());
    let journal = paths().root.join(".setup/journals/storage.jsonl");
    // A crash tore the last line of this journal.
    setup
        .host
        .files
        .get_mut(&journal)
        .unwrap()
        .extend_from_slice(b"{\"record\":\"inte");
    let exe = setup
        .host
        .files
        .keys()
        .find(|p| p.ends_with("bin/storage.exe") && p.starts_with(paths().root))
        .unwrap()
        .clone();
    setup.host.locked.insert(exe);
    let plan = setup.plan_uninstall(&cat, &["storage"], false).unwrap();
    assert!(!setup.apply(&plan, &plan.hash()).unwrap().ok());
    // The torn line is sealed, so the journal stays readable and resumable.
    assert!(setup
        .installed()
        .unwrap()
        .iter()
        .any(|i| i.name == "storage" && !i.complete));
    setup.host.locked.clear();
    assert!(setup.recover().ok());
    assert_eq!(names(&setup), ["setup"]);
}

#[test]
fn device_names_are_refused() {
    for name in ["CON", "com1", "Search.", "Search "] {
        let bad = CATALOGUE.replace("\"name\":\"Search\"", &format!("\"name\":\"{name}\""));
        assert!(
            matches!(
                Catalogue::from_json(bad.as_bytes()),
                Err(SetupError::Catalogue(_))
            ),
            "{name}"
        );
    }
}

#[test]
fn tampering_is_caught() {
    let (mut setup, cat) = fixture();
    // Payload swapped after planning.
    let plan = setup.plan_install(&cat, &bundle(), &["storage"]).unwrap();
    let src = bundle().join("storage/payload/bin/storage.exe");
    setup.host.files.insert(src, b"evil".to_vec());
    let report = setup.apply(&plan, &plan.hash()).unwrap();
    assert!(
        report
            .problems
            .iter()
            .any(|p| p.contains("does not match the plan")),
        "{report:?}"
    );
    assert_clean(&setup.host);
    assert!(setup.plan_install(&cat, &bundle(), &["storage"]).is_ok());

    // Catalogue edited outside the signed release.
    let cat_path = bundle().join("setup/payload/catalogue.json");
    setup
        .host
        .files
        .insert(cat_path, CATALOGUE.replace("Search", "Sneak").into_bytes());
    assert!(matches!(
        setup.load_catalogue(&bundle()),
        Err(SetupError::Release { .. })
    ));

    // Release envelope re-signed by someone else.
    let mut secret = [1u8; 32];
    OsRng.fill_bytes(&mut secret);
    let other = SigningKey::from_bytes(&secret);
    let env = envelope(&other, "search", &[("bin/search.exe", b"search".to_vec())]);
    setup
        .host
        .files
        .insert(bundle().join("search/release.json"), env);
    assert!(matches!(
        setup.plan_install(&cat, &bundle(), &["search"]),
        Err(SetupError::Release { .. })
    ));
}

#[test]
fn plans_outside_the_user_area_are_refused() {
    let (mut setup, _) = fixture();
    for action in [
        Action::CreateDir {
            path: PathBuf::from("/Windows/System32/evil"),
        },
        Action::CreateDir {
            path: paths().root.join("../../evil"),
        },
        Action::SetRegistry {
            key: "Software\\Microsoft\\Windows\\CurrentVersion\\Policies".into(),
            name: "x".into(),
            value: RegValue::Dword(1),
        },
    ] {
        let plan = Plan {
            units: vec![Unit {
                name: "x".into(),
                display: "X".into(),
                op: Op::Install,
                version: "1".into(),
                actions: vec![action],
                entry: None,
                requires: vec![],
            }],
            remove_data: false,
            bytes: 0,
        };
        assert!(matches!(
            setup.apply(&plan, &plan.hash()),
            Err(SetupError::Unsafe(_))
        ));
    }
}

/// Owner-run only (docs/setup/OWNER-TEST.md): real files in a temp folder,
/// real HKCU values and real Start menu shortcuts, all removed at the end.
#[cfg(windows)]
#[test]
#[ignore = "writes real HKCU keys and shortcuts; run by the owner on Windows"]
fn windows_smoke() {
    let (fake, cat) = fixture();
    let dir = tempfile::tempdir().unwrap();
    for (path, bytes) in &fake.host.files {
        if let Ok(rel) = path.strip_prefix(bundle()) {
            let out = dir.path().join("bundle").join(rel);
            std::fs::create_dir_all(out.parent().unwrap()).unwrap();
            std::fs::write(out, bytes).unwrap();
        }
    }
    let appdata = std::env::var_os("APPDATA").unwrap();
    let paths = Paths {
        root: dir.path().join("install"),
        start_menu: Path::new(&appdata)
            .join("Microsoft\\Windows\\Start Menu\\Programs\\LyfeOS test"),
    };
    let mut setup = Setup::new(SystemHost, fake.releases.inner, paths.clone());
    let bundle = dir.path().join("bundle");
    let cat2 = setup.load_catalogue(&bundle).unwrap();
    assert_eq!(cat2, cat);

    let plan = setup.plan_install(&cat, &bundle, &["explorer"]).unwrap();
    let report = setup.apply(&plan, &plan.hash()).unwrap();
    assert!(report.ok(), "{report:?}");
    assert!(paths.start_menu.join("Explorer.lnk").exists());

    let all = ["context-menu", "open-with", "startup"];
    let plan = setup.plan_features(&cat, "explorer", &all, &[]).unwrap();
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
    let key = "Software\\Classes\\Directory\\shell\\LyfeOS.explorer.context-menu";
    assert!(setup.host.reg_key_exists(key).unwrap());
    eprintln!(
        "Features are on. Right-click a folder > Show more options now; press Enter to continue."
    );
    let _ = std::io::stdin().read_line(&mut String::new());

    let plan = setup.plan_features(&cat, "explorer", &[], &all).unwrap();
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
    assert!(!setup.host.reg_key_exists(key).unwrap());

    let plan = setup
        .plan_uninstall(&cat, &["setup", "storage", "explorer"], true)
        .unwrap();
    let report = setup.apply(&plan, &plan.hash()).unwrap();
    assert!(report.ok(), "{report:?}");
    assert!(!paths.root.exists());
    assert!(!paths.start_menu.exists());
    assert!(!setup.host.reg_key_exists(UNINSTALL).unwrap());
}

#[test]
fn review_screen_and_progress_speak_plainly() {
    let (mut setup, cat) = fixture();
    let plan = setup.plan_install(&cat, &bundle(), &["storage"]).unwrap();
    let lines = plan.describe();
    assert_eq!(lines.len(), 2);
    assert!(lines[1].starts_with("Install Storage 1.0.0 ("), "{lines:?}");
    assert!(
        lines[1].ends_with("files, Start menu shortcut)"),
        "{lines:?}"
    );

    let mut seen = Vec::new();
    let report = setup
        .apply_with(&plan, &plan.hash(), &mut |p| {
            seen.push(p.clone());
            true
        })
        .unwrap();
    assert!(report.ok());
    let total: usize = plan.units.iter().map(|u| u.actions.len()).sum();
    assert_eq!(seen.len(), total);
    assert!(seen.windows(2).all(|w| w[0].done < w[1].done));
    assert_eq!(seen.last().unwrap().done, total);
    assert_eq!(seen[0].phase, Phase::Installing);

    let plan = setup.plan_uninstall(&cat, &["storage"], false).unwrap();
    assert_eq!(
        plan.describe(),
        ["Remove Storage 1.0.0 (your data and files you added are kept)"]
    );
    let err = SetupError::NotEnoughSpace {
        needed: 5 << 20,
        available: 1 << 20,
    };
    assert_eq!(
        err.to_string(),
        "not enough disk space: needs 5.0 MB, only 1.0 MB free"
    );
}

#[test]
fn failed_install_reports_rollback_progress() {
    let (mut setup, cat) = fixture();
    let plan = setup.plan_install(&cat, &bundle(), &["storage"]).unwrap();
    setup.host.disk_budget = Some(plan.bytes - 1);
    let mut phases = Vec::new();
    setup
        .apply_with(&plan, &plan.hash(), &mut |p| {
            phases.push(p.phase);
            true
        })
        .unwrap();
    assert!(phases.contains(&Phase::RollingBack));
    assert_clean(&setup.host);
}

#[test]
fn interrupted_install_can_be_finished() {
    let (mut setup, cat) = fixture();
    setup.host.crash_after_writes = Some(6);
    install(&mut setup, &cat, &["explorer"]);
    setup.host.crashed = false;
    setup.host.crash_after_writes = None;
    let report = setup.recover();
    assert!(report.ok(), "{report:?}");
    assert!(!report.interrupted.is_empty(), "{report:?}");
    let ids: Vec<&str> = report.interrupted.iter().map(String::as_str).collect();
    assert!(install(&mut setup, &cat, &ids).ok());
    assert!(names(&setup).contains(&"explorer".to_owned()) || ids.contains(&"setup"));
    // An interrupted removal is finished, not offered for reinstall.
    assert!(install(&mut setup, &cat, &["explorer"]).ok());
    let plan = setup.plan_uninstall(&cat, &["explorer"], false).unwrap();
    setup.host.crash_after_writes = Some(2);
    setup.apply(&plan, &plan.hash()).unwrap();
    setup.host.crashed = false;
    setup.host.crash_after_writes = None;
    let report = setup.recover();
    assert!(report.ok() && report.interrupted.is_empty(), "{report:?}");
}

#[test]
fn verify_and_repair_restore_damage_and_keep_data() {
    let (mut setup, cat) = fixture();
    assert!(install(&mut setup, &cat, &["explorer"]).ok());
    let plan = setup
        .plan_features(&cat, "explorer", &["startup"], &[])
        .unwrap();
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
    assert!(setup.verify().unwrap().is_empty());

    // An update by the Updater (new current.json) is not damage.
    let app = paths().app_root("explorer");
    setup.host.files.insert(
        app.join("current.json"),
        b"{\"format\":\"app-current-v1\",\"release\":\"x\"}".to_vec(),
    );
    assert!(setup.verify().unwrap().is_empty());
    setup.host.files.remove(&app.join("current.json"));
    let original = install_current(&mut setup, &cat);

    // Damage: launcher deleted, startup value removed, shortcut gone.
    setup.host.files.remove(&app.join("launch.exe"));
    setup.host.registry.clear();
    setup
        .host
        .files
        .remove(&paths().start_menu.join("Explorer.lnk"));
    setup
        .host
        .write_new(&app.join("data/notes.txt"), b"mine")
        .unwrap();
    let broken: Vec<String> = setup
        .verify()
        .unwrap()
        .into_iter()
        .map(|b| b.name)
        .collect();
    assert_eq!(broken, ["explorer", "explorer.startup", "setup"]);

    let plan = setup.plan_repair(&cat, &bundle(), &[]).unwrap();
    let report = setup.apply(&plan, &plan.hash()).unwrap();
    assert!(report.ok(), "{report:?}");
    assert!(setup.verify().unwrap().is_empty());
    assert_eq!(
        setup.host.read(&app.join("data/notes.txt")).unwrap(),
        b"mine"
    );
    assert_eq!(
        setup.host.read(&app.join("current.json")).unwrap(),
        original
    );
    assert!(names(&setup).contains(&"explorer.startup".to_owned()));
}

/// Puts back the pointer the test removed and returns it.
fn install_current(setup: &mut Setup<FakeHost, TestReleases>, cat: &Catalogue) -> Vec<u8> {
    let _ = cat;
    let app = paths().app_root("explorer");
    let rel = setup
        .host
        .list_dir(&app.join("releases"))
        .unwrap()
        .remove(0);
    let pointer = format!("{{\"format\":\"app-current-v1\",\"release\":\"{rel}\"}}").into_bytes();
    setup
        .host
        .files
        .insert(app.join("current.json"), pointer.clone());
    pointer
}

#[test]
fn uninstall_works_without_install_media() {
    let (mut setup, cat) = fixture();
    assert!(install(&mut setup, &cat, &["explorer"]).ok());
    setup.host.remove_tree(&bundle()).unwrap();
    let installed = setup.load_installed_catalogue().unwrap();
    assert_eq!(installed, cat);
    let plan = setup
        .plan_uninstall(&installed, &["setup", "storage", "explorer"], true)
        .unwrap();
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
    assert_clean(&setup.host);
}

#[test]
fn missing_media_file_is_caught_before_writing() {
    let (mut setup, cat) = fixture();
    setup
        .host
        .files
        .remove(&bundle().join("explorer/payload/res/icons.dat"));
    let err = setup
        .plan_install(&cat, &bundle(), &["explorer"])
        .unwrap_err();
    assert!(
        err.to_string().contains("missing from the install media"),
        "{err}"
    );
    assert!(!setup.host.exists(&paths().root));
}

#[test]
fn checker_reports_and_cleans_only_confirmed_leftovers() {
    let (mut setup, cat) = fixture();
    assert!(install(&mut setup, &cat, &["storage"]).ok());
    let root = paths().root;
    let run = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    let zip = "Software\\Classes\\.zip\\OpenWithProgids";
    let sz = |s: &str| RegValue::Sz(s.into());
    let h = &mut setup.host;
    // Leftovers of an Explorer that is no longer installed.
    h.write_new(&root.join("explorer/current.json"), b"{}")
        .unwrap();
    h.write_new(&root.join("explorer/releases/a/release.json"), b"{}")
        .unwrap();
    h.write_new(&root.join("explorer/notes.txt"), b"mine")
        .unwrap();
    h.write_new(&paths().start_menu.join("Explorer.lnk"), b"lnk")
        .unwrap();
    h.reg_set(run, "LyfeOS.explorer.startup", &sz("x")).unwrap();
    h.reg_set(run, "Other", &sz("y")).unwrap();
    h.reg_set(zip, "LyfeOS.explorer", &sz("")).unwrap();
    h.reg_set(zip, "Other.App", &sz("")).unwrap();
    let verb = "Software\\Classes\\Directory\\shell\\LyfeOS.explorer.context-menu";
    h.reg_set(&format!("{verb}\\command"), "", &sz("x"))
        .unwrap();
    // Installed Storage: an unfinished update download and damage.
    h.write_new(&root.join("storage/staging/x/part"), b"u")
        .unwrap();
    h.remove_file(&root.join("storage/launch.json")).unwrap();
    h.write_new(&root.join("readme.txt"), b"mine").unwrap();

    let found = setup.check(Some(&cat)).unwrap();
    let has = |f: &Finding| found.contains(f);
    assert!(has(&Finding::LeftoverFile(
        root.join("explorer/current.json")
    )));
    assert!(has(&Finding::LeftoverFile(root.join("explorer/releases"))));
    assert!(has(&Finding::LeftoverFile(
        paths().start_menu.join("Explorer.lnk")
    )));
    assert!(has(&Finding::UserFiles(root.join("explorer/notes.txt"))));
    assert!(has(&Finding::UserFiles(root.join("readme.txt"))));
    assert!(has(&Finding::UpdaterTemp(root.join("storage/staging"))));
    assert!(found
        .iter()
        .any(|f| matches!(f, Finding::Broken(b) if b.name == "storage")));
    let regs: Vec<_> = found
        .iter()
        .filter_map(|f| match f {
            Finding::LeftoverRegistry { key, name } => Some((key.as_str(), name.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(regs.len(), 3, "{regs:?}");
    assert!(found.iter().all(|f| !f.describe().is_empty()));
    // Report-only: nothing changed yet.
    assert!(setup.host.exists(&root.join("explorer/current.json")));

    // Something new after the user looked is not touched.
    setup
        .host
        .write_new(&root.join("search/current.json"), b"{}")
        .unwrap();
    let problems = setup.clean(&found, Some(&cat)).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    let h = &setup.host;
    assert_eq!(h.list_dir(&root.join("explorer")).unwrap(), ["notes.txt"]);
    assert!(!h.exists(&paths().start_menu.join("Explorer.lnk")));
    assert!(h.exists(&root.join("search/current.json")));
    assert!(h.exists(&root.join("storage/staging/x/part")));
    assert_eq!(h.reg_get(run, "LyfeOS.explorer.startup").unwrap(), None);
    assert_eq!(h.reg_get(run, "Other").unwrap(), Some(sz("y")));
    assert_eq!(h.reg_get(zip, "Other.App").unwrap(), Some(sz("")));
    assert!(!h.reg_key_exists(verb).unwrap());

    // Repair fixes the damage; the checker is then down to the user's files.
    let plan = setup.plan_repair(&cat, &bundle(), &[]).unwrap();
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
    assert_eq!(
        setup.check(Some(&cat)).unwrap(),
        [
            // Appeared after the user looked: reported now, cleaned next time.
            Finding::LeftoverFile(root.join("search/current.json")),
            Finding::UserFiles(root.join("explorer/notes.txt")),
            Finding::UserFiles(root.join("readme.txt")),
        ]
    );
}

#[test]
fn checker_regressions_data_orphan_setup_folder_and_interruptions() {
    let (mut setup, cat) = fixture();
    let before = snapshot(&setup.host);
    // An installed app's own data folder is normal: all clear.
    assert!(install(&mut setup, &cat, &["storage"]).ok());
    let data = paths().app_root("storage").join("data/notes.txt");
    setup.host.write_new(&data, b"mine").unwrap();
    assert_eq!(setup.check(Some(&cat)).unwrap(), []);
    setup.host.remove_file(&data).unwrap();
    setup
        .host
        .remove_dir_if_empty(data.parent().unwrap())
        .unwrap();

    // Power lost mid-install of Search: the checker offers to finish the
    // tidy-up, and cleaning leaves exactly what was there before Search.
    let installed = snapshot(&setup.host);
    let plan = setup.plan_install(&cat, &bundle(), &["search"]).unwrap();
    setup.host.crash_after_writes = Some(2);
    let _ = setup.apply(&plan, &plan.hash());
    setup.host.crashed = false;
    setup.host.crash_after_writes = None;
    let found = setup.check(Some(&cat)).unwrap();
    assert!(
        found.contains(&Finding::Interrupted("search".into())),
        "{found:?}"
    );
    assert_eq!(
        setup.clean(&found, Some(&cat)).unwrap(),
        Vec::<String>::new()
    );
    assert_eq!(snapshot(&setup.host), installed);

    // A `.setup` folder with no journals (e.g. copied back from a backup)
    // is a leftover; cleaning it also removes the `Programs` folder we made.
    let plan = setup
        .plan_uninstall(&cat, &["setup", "storage"], false)
        .unwrap();
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
    assert_eq!(snapshot(&setup.host), before);
    let parents = paths().root.join(".setup/parents");
    setup
        .host
        .append_line(&parents, "/u/Local/Programs")
        .unwrap();
    let found = setup.check(Some(&cat)).unwrap();
    assert_eq!(found, [Finding::LeftoverFile(paths().root.join(".setup"))]);
    assert_eq!(
        setup.clean(&found, Some(&cat)).unwrap(),
        Vec::<String>::new()
    );
    assert_eq!(snapshot(&setup.host), before);
}

#[test]
fn update_screen_lists_what_a_newer_pack_offers() {
    let (mut setup, cat, key) = fixture_with_key();
    assert!(install(&mut setup, &cat, &["explorer"]).ok());
    let pack = PathBuf::from("/media/pack2");
    let files = [("bin/explorer.exe", b"explorer 2".to_vec())];
    setup
        .host
        .write_new(
            &pack.join("explorer/release.json"),
            &envelope_v(&key, "explorer", "2.0.0", &files),
        )
        .unwrap();
    let rows = setup.updates(&cat, Some(&pack)).unwrap();
    let names: Vec<_> = rows.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(names, ["explorer", "setup", "storage"]);
    assert!(rows[0].has_update());
    assert!(rows[0].describe().ends_with("1.0.0 -> 2.0.0"), "{rows:?}");
    assert!(!rows[1].has_update() && rows[1].available.is_none());
    // A release signed with another key is refused, not offered.
    let mut other = [0u8; 32];
    OsRng.fill_bytes(&mut other);
    setup
        .host
        .remove_file(&pack.join("explorer/release.json"))
        .unwrap();
    setup
        .host
        .write_new(
            &pack.join("explorer/release.json"),
            &envelope_v(&SigningKey::from_bytes(&other), "explorer", "2.0.0", &files),
        )
        .unwrap();
    assert!(setup.updates(&cat, Some(&pack)).is_err());
    // Features are not apps, and apps not installed cannot be updated.
    assert!(setup.update_app("search", &pack).is_err());
    assert!(setup.go_back("search").is_err());
    // Without a pack the installed apps are still listed.
    let rows = setup.updates(&cat, None).unwrap();
    assert!(rows.len() == 3 && rows.iter().all(|r| r.available.is_none()));
}

#[test]
fn update_from_a_pack_goes_through_the_real_updater() {
    let (mut setup, cat, key) = fixture_with_key();
    assert!(install(&mut setup, &cat, &["explorer"]).ok());
    let dir = tempfile::tempdir().unwrap();
    for (path, bytes) in &setup.host.files {
        if let Ok(rel) = path.strip_prefix(&paths().root) {
            let out = dir.path().join("root").join(rel);
            std::fs::create_dir_all(out.parent().unwrap()).unwrap();
            std::fs::write(out, bytes).unwrap();
        }
    }
    let app = dir.path().join("root/explorer");
    let pack = dir.path().join("pack/explorer");
    let files = [("bin/explorer.exe", b"explorer 2".to_vec())];
    std::fs::create_dir_all(pack.join("payload/bin")).unwrap();
    std::fs::write(
        pack.join("release.json"),
        envelope_v(&key, "explorer", "2.0.0", &files),
    )
    .unwrap();
    // Tampered payload: refused, nothing changes.
    std::fs::write(pack.join("payload/bin/explorer.exe"), b"explorer X").unwrap();
    let real = &setup.releases.inner;
    assert!(real.update(&app, "explorer", &pack).is_err());
    assert_eq!(real.inspect(&app, "explorer").unwrap(), "1.0.0");
    // Good payload: updated, and the launcher starts the new release.
    std::fs::write(pack.join("payload/bin/explorer.exe"), b"explorer 2").unwrap();
    assert_eq!(real.update(&app, "explorer", &pack).unwrap(), "2.0.0");
    assert_eq!(real.inspect(&app, "explorer").unwrap(), "2.0.0");
    let exe = setup_launcher::resolve(&app).unwrap();
    assert_eq!(std::fs::read(exe).unwrap(), b"explorer 2");
    // Same pack again: nothing newer, nothing changes.
    assert_eq!(real.update(&app, "explorer", &pack).unwrap(), "2.0.0");
    // The first version is still there to go back to, and it is the last one.
    assert_eq!(real.previous(&app, "explorer").unwrap(), "1.0.0");
    assert_eq!(real.go_back(&app, "explorer").unwrap(), "1.0.0");
    let exe = setup_launcher::resolve(&app).unwrap();
    assert_eq!(std::fs::read(exe).unwrap(), b"explorer");
    assert_eq!(real.previous(&app, "explorer"), None);
    assert!(real.go_back(&app, "explorer").is_err());
    // And the update can be had again.
    assert_eq!(real.update(&app, "explorer", &pack).unwrap(), "2.0.0");
}

const OLD_EXPLORER: &str = "explorer/explorer.exe";
const NEW_EXPLORER: &str = "explorer/explorer-app.exe";

fn explorer_catalogue(exe: &str) -> String {
    CATALOGUE.replace("bin/explorer.exe", exe)
}

/// Explorer as installed before its program was renamed, with its shortcut and
/// startup entry, then switched to the renamed release the way the Updater does
/// it: a new release folder and pointer, `launch.json` left as it was.
fn installed_before_the_rename() -> (Setup<FakeHost, TestReleases>, Catalogue, String) {
    let (mut setup, _, key) = fixture_with_key();
    let files = |app: &str, files: Vec<(&str, Vec<u8>)>, host: &mut FakeHost| {
        host.remove_tree(&bundle().join(app)).unwrap();
        add_release(host, &key, app, files);
    };
    let text = explorer_catalogue(OLD_EXPLORER);
    files(
        "setup",
        vec![
            ("bin/launch.exe", b"launcher".to_vec()),
            ("bin/setup.exe", b"setup".to_vec()),
            ("catalogue.json", text.into_bytes()),
        ],
        &mut setup.host,
    );
    files(
        "explorer",
        vec![(OLD_EXPLORER, b"old".to_vec())],
        &mut setup.host,
    );
    let catalogue = setup.load_catalogue(&bundle()).unwrap();
    assert!(install(&mut setup, &catalogue, &["explorer"]).ok());
    let plan = setup
        .plan_features(&catalogue, "explorer", &["startup"], &[])
        .unwrap();
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());

    let renamed = envelope_v(
        &key,
        "explorer",
        "1.1.0",
        &[(NEW_EXPLORER, b"new".to_vec())],
    );
    let release = setup
        .releases
        .verify(&renamed, "explorer")
        .unwrap()
        .release_id;
    (setup, catalogue, {
        String::from_utf8(renamed).unwrap() + "\n" + &release
    })
}

fn switch_to(setup: &mut Setup<FakeHost, TestReleases>, renamed: &str) {
    let (envelope, release) = renamed.split_once('\n').unwrap();
    let app = paths().app_root("explorer");
    let dir = app.join("releases").join(release);
    setup
        .host
        .write_new(&dir.join("release.json"), envelope.as_bytes())
        .unwrap();
    setup
        .host
        .write_new(&dir.join("payload").join(NEW_EXPLORER), b"new")
        .unwrap();
    let pointer = format!(r#"{{"format":"app-current-v1","release":"{release}"}}"#);
    setup.host.remove_file(&app.join("current.json")).unwrap();
    setup
        .host
        .write_new(&app.join("current.json"), pointer.as_bytes())
        .unwrap();
}

#[test]
fn a_renamed_program_is_followed_and_shortcuts_keep_working() {
    let (mut setup, _, renamed) = installed_before_the_rename();
    let app = paths().app_root("explorer");
    let config = app.join("launch.json");
    let registry = setup.host.registry.clone();
    let shortcut = paths().start_menu.join("Explorer.lnk");
    let target = setup.host.files[&shortcut].clone();
    // Nothing to do while the old release is the active one.
    assert_eq!(setup.relink_all().unwrap(), Vec::<String>::new());

    switch_to(&mut setup, &renamed);
    // Before the repair the checker says so.
    assert!(setup.verify().unwrap().iter().any(|b| b.name == "explorer"));
    assert_eq!(setup.relink_all().unwrap(), ["explorer"]);
    assert_eq!(
        setup.host.files[&config],
        format!(r#"{{"exe":"{NEW_EXPLORER}"}}"#).into_bytes()
    );
    assert_eq!(setup.verify().unwrap(), vec![]);
    assert_eq!(setup.relink_all().unwrap(), Vec::<String>::new());
    // Both point at launch.exe, which did not move.
    assert_eq!(setup.host.registry, registry);
    assert_eq!(setup.host.files[&shortcut], target);

    // A journal from before the rename still removes everything.
    let catalogue = setup.load_catalogue(&bundle()).unwrap();
    let plan = setup
        .plan_uninstall(&catalogue, &["explorer", "storage", "setup"], false)
        .unwrap();
    assert!(setup.apply(&plan, &plan.hash()).unwrap().ok());
    assert!(!setup.host.exists(&app));
}

#[test]
fn a_lost_launch_json_of_a_renamed_program_is_written_again() {
    let (mut setup, _, renamed) = installed_before_the_rename();
    switch_to(&mut setup, &renamed);
    let config = paths().app_root("explorer").join("launch.json");
    setup.host.remove_file(&config).unwrap();
    assert_eq!(setup.relink_all().unwrap(), ["explorer"]);
    assert!(setup.host.exists(&config));
}
