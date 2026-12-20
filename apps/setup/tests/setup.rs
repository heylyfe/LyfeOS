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

fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn envelope(key: &SigningKey, app: &str, files: &[(&str, Vec<u8>)]) -> Vec<u8> {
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
        version: Version::parse("1.0.0").unwrap(),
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
    let mut secret = [0u8; 32];
    OsRng.fill_bytes(&mut secret);
    let key = SigningKey::from_bytes(&secret);
    let mut host = FakeHost::default();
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
    (setup, catalogue)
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
    assert_eq!(
        host.reg_get(UNINSTALL, "DisplayName").unwrap(),
        Some(RegValue::Sz("LyfeOS".into()))
    );
    // Shell integration is off by default.
    assert!(
        host.registry.keys().all(|k| k == UNINSTALL),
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
    assert!(!setup.host.registry.keys().any(|k| k.contains("Classes")));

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
fn never_adopts_a_folder_it_did_not_create() {
    let (mut setup, cat) = fixture();
    let app = paths().app_root("storage");
    let theirs = app.join("my-build/storage.exe");
    setup.host.write_new(&theirs, b"own build").unwrap();
    let err = setup
        .plan_install(&cat, &bundle(), &["storage"])
        .unwrap_err();
    assert!(matches!(err, SetupError::Unsafe(_)), "{err}");

    // Appearing between plan and apply: refused there too, and left alone.
    setup.host.remove_tree(&app).unwrap();
    let plan = setup.plan_install(&cat, &bundle(), &["storage"]).unwrap();
    setup.host.write_new(&theirs, b"own build").unwrap();
    let report = setup.apply(&plan, &plan.hash()).unwrap();
    assert!(!report.ok());
    assert_eq!(setup.host.read(&theirs).unwrap(), b"own build");
    assert!(setup.installed().unwrap().is_empty());

    // Only data kept from an earlier uninstall is fine.
    setup.host.remove_tree(&app).unwrap();
    setup
        .host
        .write_new(&app.join("data/notes.txt"), b"mine")
        .unwrap();
    assert!(install(&mut setup, &cat, &["storage"]).ok());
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
