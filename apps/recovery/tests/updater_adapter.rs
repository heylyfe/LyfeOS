//! Recovery against the real Updater (apps/updater): signed releases in a
//! temporary directory, corrupted payloads and pointers, and a lying swap.
#![cfg(feature = "updater")]

use ed25519_dalek::{Signature, Signer, SigningKey};
use rand_core::{OsRng, RngCore};
use recovery::adapters::UpdaterReleases;
use recovery::{
    Confirmation, Finding, MemoryJournal, Observation, PlanError, Recovery, RecoveryRequest,
    RunStatus, StepOutcome,
};
use semver::Version;
use sha2::{Digest, Sha256};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;
use updater_core::{
    verify_release, AtomicSwap, Layout, ReleaseFile, ReleaseManifest, SignedRelease, Updater,
    MANIFEST_FORMAT,
};

const APP: &str = "Explorer";
const USER_DATA: &[u8] = b"user data must survive recovery";

struct Release {
    id: String,
    bytes: Vec<u8>,
    files: Vec<(String, Vec<u8>)>,
}

struct Fixture {
    _temp: TempDir,
    layout: Layout,
    signing: SigningKey,
    releases: Vec<Release>,
}

fn signing_key() -> SigningKey {
    let mut secret = [0u8; 32];
    OsRng.fill_bytes(&mut secret);
    SigningKey::from_bytes(&secret)
}

fn make_release(signing: &SigningKey, version: &str) -> Release {
    let files = vec![
        (
            "bin/app.exe".to_owned(),
            format!("app {version}").into_bytes(),
        ),
        (
            "defaults/theme.json".to_owned(),
            b"{\"theme\":\"paper\"}".to_vec(),
        ),
    ];
    let manifest = ReleaseManifest {
        format: MANIFEST_FORMAT.to_owned(),
        application: APP.to_owned(),
        version: Version::parse(version).unwrap(),
        files: files
            .iter()
            .map(|(path, bytes)| ReleaseFile {
                path: path.clone(),
                url: format!("https://releases.test/{version}/{path}"),
                size: bytes.len() as u64,
                sha256: hex::encode(Sha256::digest(bytes)),
            })
            .collect(),
    };
    let canonical = serde_json::to_vec(&manifest).unwrap();
    let signature: Signature = signing.sign(&canonical);
    let signed = SignedRelease {
        manifest,
        signature: hex::encode(signature.to_bytes()),
    };
    let bytes = serde_json::to_vec(&signed).unwrap();
    let id = verify_release(&bytes, &signing.verifying_key(), APP)
        .unwrap()
        .release_id()
        .to_owned();
    Release { id, bytes, files }
}

impl Fixture {
    /// Installs every version; the last one is active.
    fn new(versions: &[&str]) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let layout = Layout::new(temp.path().join("state"));
        let signing = signing_key();
        let releases: Vec<Release> = versions
            .iter()
            .map(|version| make_release(&signing, version))
            .collect();
        for release in &releases {
            let dir = release_dir(&layout, &release.id);
            fs::create_dir_all(dir.join("payload")).unwrap();
            fs::write(dir.join("release.json"), &release.bytes).unwrap();
            for (path, bytes) in &release.files {
                let file = payload_file(&layout, &release.id, path);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, bytes).unwrap();
            }
        }
        fs::create_dir_all(layout.root().join("staging")).unwrap();
        fs::create_dir_all(layout.data_dir()).unwrap();
        fs::write(layout.data_dir().join("user.json"), USER_DATA).unwrap();
        let fixture = Self {
            _temp: temp,
            layout,
            signing,
            releases,
        };
        fixture.point_at(fixture.releases.len() - 1);
        fixture
    }

    fn point_at(&self, index: usize) {
        fs::write(
            self.layout.root().join("current.json"),
            format!(
                "{{\"format\":\"app-current-v1\",\"release\":\"{}\"}}",
                self.releases[index].id
            ),
        )
        .unwrap();
    }

    fn updater(&self) -> Updater {
        Updater::new(self.layout.clone(), self.signing.verifying_key(), APP)
    }

    fn store(&self, updater: Updater) -> UpdaterReleases {
        UpdaterReleases::new(
            updater,
            self.layout.clone(),
            self.signing.verifying_key(),
            APP,
        )
    }

    fn engine(&self) -> Recovery<MemoryJournal> {
        Recovery::new(MemoryJournal::new()).with_release_store(Box::new(self.store(self.updater())))
    }

    fn corrupt(&self, index: usize) {
        fs::write(
            payload_file(&self.layout, &self.releases[index].id, "bin/app.exe"),
            b"tampered",
        )
        .unwrap();
    }

    /// Independent check with a fresh Updater, not through Recovery.
    fn active_version(&self) -> Option<String> {
        self.updater()
            .inspect()
            .ok()
            .map(|state| state.version.to_string())
    }

    fn assert_user_data(&self) {
        assert_eq!(
            fs::read(self.layout.data_dir().join("user.json")).unwrap(),
            USER_DATA
        );
    }
}

fn release_dir(layout: &Layout, id: &str) -> PathBuf {
    layout.root().join("releases").join(id)
}

fn payload_file(layout: &Layout, id: &str, relative: &str) -> PathBuf {
    relative
        .split('/')
        .fold(release_dir(layout, id).join("payload"), |path, part| {
            path.join(part)
        })
}

fn rollback() -> RecoveryRequest {
    RecoveryRequest::RollbackRelease {
        application: APP.into(),
        to: None,
    }
}

fn repair() -> RecoveryRequest {
    RecoveryRequest::RepairRelease {
        application: APP.into(),
    }
}

#[test]
fn healthy_install_scans_clean_and_lists_releases_in_version_order() {
    let fixture = Fixture::new(&["1.0.0", "1.10.0", "1.2.0"]);
    let mut store = fixture.store(fixture.updater());
    let retained = recovery::ReleaseStore::retained(&mut store).unwrap();
    let versions: Vec<_> = retained
        .iter()
        .map(|release| release.version.clone().unwrap())
        .collect();
    assert_eq!(versions, ["1.0.0", "1.2.0", "1.10.0"]);
    assert!(fixture.engine().scan().is_healthy());
}

#[test]
fn rollback_to_previous_release_is_verified_independently() {
    let fixture = Fixture::new(&["1.0.0", "1.1.0"]);
    let mut recovery = fixture.engine();
    let plan = recovery.plan(&[rollback()]).unwrap();
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(report.status, RunStatus::Verified, "{report}");
    assert_eq!(fixture.active_version().as_deref(), Some("1.0.0"));
    fixture.assert_user_data();
    // Both releases are still on disk.
    assert!(release_dir(&fixture.layout, &fixture.releases[1].id).exists());
}

#[test]
fn corrupt_active_payload_is_found_and_repaired() {
    let fixture = Fixture::new(&["1.0.0", "1.1.0"]);
    fixture.corrupt(1);
    let mut recovery = fixture.engine();
    let scan = recovery.scan();
    let request = scan
        .findings
        .iter()
        .find_map(|finding| match finding {
            Finding::ReleaseUnverified { repair, .. } => repair.clone(),
            _ => None,
        })
        .expect("unverified active release with a repair");
    let plan = recovery.plan(&[request]).unwrap();
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(report.status, RunStatus::Verified, "{report}");
    // 1.1.0 is tried first and refused by the Updater's own verification.
    assert_eq!(report.steps[0].attempts.len(), 2, "{report}");
    assert_eq!(fixture.active_version().as_deref(), Some("1.0.0"));
    fixture.assert_user_data();
}

#[test]
fn garbage_activation_pointer_is_repaired() {
    let fixture = Fixture::new(&["1.0.0", "1.1.0"]);
    fs::write(fixture.layout.root().join("current.json"), b"{not json").unwrap();
    let mut recovery = fixture.engine();
    let plan = recovery.plan(&[repair()]).unwrap();
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(report.status, RunStatus::Verified, "{report}");
    assert_eq!(fixture.active_version().as_deref(), Some("1.1.0"));
}

#[test]
fn every_release_corrupt_fails_safely_and_honestly() {
    let fixture = Fixture::new(&["1.0.0", "1.1.0"]);
    fixture.corrupt(0);
    fixture.corrupt(1);
    let mut recovery = fixture.engine();
    let plan = recovery.plan(&[repair()]).unwrap();
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(report.status, RunStatus::Failed, "{report}");
    assert!(matches!(
        report.steps[0].outcome,
        StepOutcome::Unchanged {
            observed: Observation::ReleaseUnverified(_),
            ..
        }
    ));
    assert_eq!(fixture.active_version(), None);
    fixture.assert_user_data();
}

/// Claims the pointer was replaced but leaves it alone.
struct LyingSwap;

impl AtomicSwap for LyingSwap {
    fn replace(&self, replacement: &Path, _target: &Path) -> io::Result<()> {
        let _ = fs::remove_file(replacement);
        Ok(())
    }
}

#[test]
fn rollback_through_a_lying_swap_is_never_reported_as_done() {
    let fixture = Fixture::new(&["1.0.0", "1.1.0"]);
    let updater = Updater::with_atomic_swap(
        fixture.layout.clone(),
        fixture.signing.verifying_key(),
        APP,
        Arc::new(LyingSwap),
    );
    let mut recovery =
        Recovery::new(MemoryJournal::new()).with_release_store(Box::new(fixture.store(updater)));
    let plan = recovery.plan(&[rollback()]).unwrap();
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_ne!(report.status, RunStatus::Verified, "{report}");
    assert!(!report.steps[0].outcome.is_verified());
    assert_eq!(fixture.active_version().as_deref(), Some("1.1.0"));
    assert!(report.to_string().contains("1.1.0"), "{report}");
}

#[test]
fn release_signed_by_another_key_is_flagged_and_never_used() {
    let fixture = Fixture::new(&["1.0.0", "1.1.0"]);
    let foreign = make_release(&signing_key(), "0.9.0");
    let dir = release_dir(&fixture.layout, &foreign.id);
    fs::create_dir_all(dir.join("payload")).unwrap();
    fs::write(dir.join("release.json"), &foreign.bytes).unwrap();

    let mut recovery = fixture.engine();
    let scan = recovery.scan();
    assert!(scan.findings.iter().any(|finding| matches!(
        finding,
        Finding::RetainedReleaseInvalid { release_id, .. } if *release_id == foreign.id
    )));
    let explicit = RecoveryRequest::RollbackRelease {
        application: APP.into(),
        to: Some(foreign.id.clone()),
    };
    assert!(matches!(
        recovery.plan(&[explicit]),
        Err(PlanError::NoCandidate(_))
    ));
}
