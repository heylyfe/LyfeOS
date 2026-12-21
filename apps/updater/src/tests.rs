use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use ed25519_dalek::{Signature, Signer, SigningKey};
use rand_core::{OsRng, RngCore};
use semver::Version;
use sha2::{Digest, Sha256};
use tempfile::TempDir;

use crate::layout::Layout;
use crate::manifest::{verify_release, ReleaseFile, ReleaseManifest, SignedRelease};
use crate::swap::{AtomicSwap, OsAtomicSwap};
use crate::updater::{
    ReleaseSource, UpdateEvent, UpdateReporter, UpdateStage, UpdateStatus, Updater,
};
use crate::{
    delta_manifest_url, ChunkParams, DeltaFile, DeltaManifest, DownloadError, HealthCheck,
    InstallState, ReleaseNotes, SignedDelta, UpdateConsent, UpdateError, DELTA_FORMAT,
    MANIFEST_FORMAT, RELEASE_NOTES_PATH,
};

const APPLICATION: &str = "Example";
const MANIFEST_URL: &str = "https://releases.test/manifest.json";
const USER_DATA: &[u8] = b"user settings must survive";

struct FakeRelease {
    signed: SignedRelease,
    bytes: Vec<u8>,
    contents: BTreeMap<String, Vec<u8>>,
    release_id: String,
}

impl FakeRelease {
    fn source(&self) -> FakeSource {
        let mut responses = BTreeMap::new();
        responses.insert(
            MANIFEST_URL.to_string(),
            Response::Complete(self.bytes.clone()),
        );
        for file in &self.signed.manifest.files {
            responses.insert(
                file.url.clone(),
                Response::Complete(self.contents[&file.path].clone()),
            );
        }
        FakeSource {
            responses,
            ..FakeSource::default()
        }
    }
}

enum Response {
    Complete(Vec<u8>),
    Truncated { bytes: Vec<u8>, written: usize },
    Failure(String),
}

struct FakeSource {
    responses: BTreeMap<String, Response>,
    range_calls: Vec<(String, u64, u64)>,
    full_calls: Vec<String>,
    full_failures: BTreeSet<String>,
    fail_range_from: Option<usize>,
    range_supported: bool,
    ignore_ranges: bool,
}

impl Default for FakeSource {
    fn default() -> Self {
        Self {
            responses: BTreeMap::new(),
            range_calls: Vec::new(),
            full_calls: Vec::new(),
            full_failures: BTreeSet::new(),
            fail_range_from: None,
            range_supported: true,
            ignore_ranges: false,
        }
    }
}

impl FakeSource {
    fn full_calls_for(&self, url: &str) -> usize {
        self.full_calls
            .iter()
            .filter(|candidate| candidate.as_str() == url)
            .count()
    }
}

impl ReleaseSource for FakeSource {
    fn fetch(&mut self, url: &str, output: &mut dyn Write) -> Result<(), DownloadError> {
        self.full_calls.push(url.to_string());
        if self.full_failures.contains(url) {
            return Err(DownloadError::new("injected full-download failure"));
        }
        let response = self
            .responses
            .get(url)
            .ok_or_else(|| DownloadError::new("missing fake response"))?;
        match response {
            Response::Complete(bytes) => output.write_all(bytes).map_err(DownloadError::from),
            Response::Truncated { bytes, written } => output
                .write_all(&bytes[..*written])
                .map_err(DownloadError::from),
            Response::Failure(message) => Err(DownloadError::new(message.clone())),
        }
    }

    fn fetch_range(
        &mut self,
        url: &str,
        offset: u64,
        length: u64,
        output: &mut dyn Write,
    ) -> Result<(), DownloadError> {
        self.range_calls.push((url.to_string(), offset, length));
        if !self.range_supported {
            return Err(DownloadError::new("range requests are unsupported"));
        }
        if self
            .fail_range_from
            .is_some_and(|failure| self.range_calls.len() >= failure)
        {
            return Err(DownloadError::new("injected persistent range failure"));
        }
        let response = self
            .responses
            .get(url)
            .ok_or_else(|| DownloadError::new("missing fake range response"))?;
        let (bytes, truncated) = match response {
            Response::Complete(bytes) => (bytes, None),
            Response::Truncated { bytes, written } => (bytes, Some(*written)),
            Response::Failure(message) => return Err(DownloadError::new(message.clone())),
        };
        if self.ignore_ranges {
            return output.write_all(bytes).map_err(DownloadError::from);
        }
        let start = usize::try_from(offset).map_err(|_| DownloadError::new("bad range"))?;
        let length = usize::try_from(length).map_err(|_| DownloadError::new("bad range"))?;
        let end = start
            .checked_add(length)
            .ok_or_else(|| DownloadError::new("bad range"))?;
        let selected = bytes
            .get(start..end)
            .ok_or_else(|| DownloadError::new("bad range"))?;
        match truncated {
            Some(written) => output
                .write_all(&selected[..written.min(selected.len())])
                .map_err(DownloadError::from),
            None => output.write_all(selected).map_err(DownloadError::from),
        }
    }
}

struct Fixture {
    _temp: TempDir,
    layout: Layout,
    signing: SigningKey,
    active: FakeRelease,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let layout = Layout::new(temp.path().join("state"));
        layout.initialize().unwrap();
        let mut secret = [0u8; 32];
        OsRng.fill_bytes(&mut secret);
        let signing = SigningKey::from_bytes(&secret);
        let active = make_release(
            &signing,
            "1.0.0",
            &[
                ("bin/app.exe", &b"old application"[..]),
                ("defaults/config.json", &b"{\"theme\":\"paper\"}"[..]),
            ],
        );
        install_release(&layout, &active);
        fs::create_dir_all(layout.data_dir()).unwrap();
        fs::write(layout.data_dir().join("user.json"), USER_DATA).unwrap();
        Self {
            _temp: temp,
            layout,
            signing,
            active,
        }
    }

    fn target(&self, version: &str) -> FakeRelease {
        make_release(
            &self.signing,
            version,
            &[
                ("bin/app.exe", &b"new application"[..]),
                ("defaults/config.json", &b"{\"theme\":\"sky\"}"[..]),
            ],
        )
    }

    fn updater(&self) -> Updater {
        Updater::new(
            self.layout.clone(),
            self.signing.verifying_key(),
            APPLICATION,
        )
    }

    fn assert_user_data(&self) {
        assert_eq!(
            fs::read(self.layout.data_dir().join("user.json")).unwrap(),
            USER_DATA
        );
    }
}

#[derive(Default)]
struct RecordingReporter {
    events: Vec<UpdateEvent>,
}

impl UpdateReporter for RecordingReporter {
    fn publish(&mut self, event: UpdateEvent) {
        self.events.push(event);
    }
}

struct FailingSwap {
    calls: AtomicUsize,
    fail_call: usize,
}

impl AtomicSwap for FailingSwap {
    fn replace(&self, replacement: &Path, target: &Path) -> io::Result<()> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        if call == self.fail_call {
            Err(io::Error::other("injected activation swap failure"))
        } else {
            OsAtomicSwap.replace(replacement, target)
        }
    }
}

struct CorruptingSwap {
    layout: Layout,
    new_release: String,
    old_release: String,
    calls: AtomicUsize,
}

impl AtomicSwap for CorruptingSwap {
    fn replace(&self, replacement: &Path, target: &Path) -> io::Result<()> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        OsAtomicSwap.replace(replacement, target)?;
        let release = match call {
            1 => &self.new_release,
            2 => &self.old_release,
            _ => return Ok(()),
        };
        fs::write(
            payload_file(&self.layout, release, "bin/app.exe"),
            b"corrupted",
        )?;
        Ok(())
    }
}

struct FailingHealth {
    calls: AtomicUsize,
}

impl HealthCheck for FailingHealth {
    fn check(&self, _candidate: &InstallState) -> Result<(), String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Err("injected unhealthy application".to_string())
    }
}

struct RecordingConsent {
    accept: bool,
    layout: Layout,
    seen: Mutex<Vec<String>>,
}

impl UpdateConsent for RecordingConsent {
    fn review(&self, notes: Option<&ReleaseNotes>) -> Result<bool, String> {
        assert_eq!(fs::read_dir(self.layout.staging_dir()).unwrap().count(), 0);
        self.seen.lock().unwrap().push(
            notes
                .map(ReleaseNotes::render)
                .unwrap_or_else(|| "<none>".to_string()),
        );
        Ok(self.accept)
    }
}

#[test]
fn update_reports_only_the_verified_active_version() {
    let fixture = Fixture::new();
    let target = fixture.target("2.0.0");
    let mut source = target.source();
    let mut reporter = RecordingReporter::default();
    let updater = fixture.updater();

    let report = updater.update(&mut source, MANIFEST_URL, &mut reporter);

    assert_eq!(report.status, UpdateStatus::Updated);
    assert_eq!(report.stage, UpdateStage::Complete);
    assert_eq!(report.active.unwrap().version, Version::new(2, 0, 0));
    assert_eq!(updater.inspect().unwrap().release_id, target.release_id);
    assert!(fixture
        .layout
        .release_dir(&fixture.active.release_id)
        .exists());
    assert!(reporter.events.iter().any(|event| matches!(
        event,
        UpdateEvent::Activating { version } if *version == Version::new(2, 0, 0)
    )));
    assert!(!reporter
        .events
        .iter()
        .any(|event| matches!(event, UpdateEvent::RollingBack { .. })));
    fixture.assert_user_data();
}

#[test]
fn explicit_rollback_verifies_the_restored_release() {
    let fixture = Fixture::new();
    let target = fixture.target("2.0.0");
    let mut source = target.source();
    let updater = fixture.updater();
    let mut update_reporter = RecordingReporter::default();
    let report = updater.update(&mut source, MANIFEST_URL, &mut update_reporter);
    assert_eq!(report.status, UpdateStatus::Updated);
    let mut rollback_reporter = RecordingReporter::default();

    let restored = updater
        .rollback_to(&fixture.active.release_id, &mut rollback_reporter)
        .unwrap();

    assert_eq!(restored.version, Version::new(1, 0, 0));
    assert_eq!(restored.release_id, fixture.active.release_id);
    assert_eq!(
        updater.inspect().unwrap().release_id,
        fixture.active.release_id
    );
    assert!(rollback_reporter
        .events
        .iter()
        .any(|event| matches!(event, UpdateEvent::RollingBack { .. })));
    fixture.assert_user_data();
}

#[test]
fn tampered_manifest_is_rejected_without_changing_the_active_release() {
    let fixture = Fixture::new();
    let target = fixture.target("2.0.0");
    let mut source = target.source();
    let mut tampered = target.signed.clone();
    tampered.manifest.version = Version::new(9, 0, 0);
    source.responses.insert(
        MANIFEST_URL.to_string(),
        Response::Complete(serde_json::to_vec(&tampered).unwrap()),
    );
    let mut reporter = RecordingReporter::default();

    let report = fixture
        .updater()
        .update(&mut source, MANIFEST_URL, &mut reporter);

    assert_eq!(report.status, UpdateStatus::Unchanged);
    assert_eq!(report.stage, UpdateStage::Verify);
    assert_eq!(report.active.unwrap().version, Version::new(1, 0, 0));
    assert!(report.message.contains("signature"));
    assert_eq!(
        fixture.updater().inspect().unwrap().release_id,
        fixture.active.release_id
    );
    assert!(!reporter
        .events
        .iter()
        .any(|event| matches!(event, UpdateEvent::Activating { .. })));
    fixture.assert_user_data();
}

#[test]
fn truncated_download_fails_size_verification_and_cleans_staging() {
    let fixture = Fixture::new();
    let target = fixture.target("2.0.0");
    let mut source = target.source();
    let file = &target.signed.manifest.files[0];
    let bytes = target.contents[&file.path].clone();
    source.responses.insert(
        file.url.clone(),
        Response::Truncated {
            written: bytes.len() - 1,
            bytes,
        },
    );
    let mut reporter = RecordingReporter::default();

    let report = fixture
        .updater()
        .update(&mut source, MANIFEST_URL, &mut reporter);

    assert_eq!(report.status, UpdateStatus::Unchanged);
    assert_eq!(report.stage, UpdateStage::Verify);
    assert!(report.message.contains("size mismatch"));
    assert_eq!(
        fixture.updater().inspect().unwrap().release_id,
        fixture.active.release_id
    );
    assert_eq!(
        fs::read_dir(fixture.layout.staging_dir()).unwrap().count(),
        0
    );
    fixture.assert_user_data();
}

#[test]
fn failed_activation_swap_rolls_back_and_verifies_the_old_release() {
    let fixture = Fixture::new();
    let target = fixture.target("2.0.0");
    let mut source = target.source();
    let swap = Arc::new(FailingSwap {
        calls: AtomicUsize::new(0),
        fail_call: 1,
    });
    let updater = Updater::with_atomic_swap(
        fixture.layout.clone(),
        fixture.signing.verifying_key(),
        APPLICATION,
        swap.clone(),
    );
    let mut reporter = RecordingReporter::default();

    let report = updater.update(&mut source, MANIFEST_URL, &mut reporter);

    assert_eq!(report.status, UpdateStatus::RolledBack);
    assert_eq!(report.stage, UpdateStage::Rollback);
    assert_eq!(
        report.active.as_ref().unwrap().version,
        Version::new(1, 0, 0)
    );
    assert!(report.message.contains("rollback verified"));
    assert_eq!(swap.calls.load(Ordering::SeqCst), 2);
    assert_eq!(
        updater.inspect().unwrap().release_id,
        fixture.active.release_id
    );
    assert!(reporter
        .events
        .iter()
        .any(|event| matches!(event, UpdateEvent::RollingBack { .. })));
    fixture.assert_user_data();
}

#[test]
fn rollback_is_not_claimed_when_the_restored_payload_fails_verification() {
    let fixture = Fixture::new();
    let target = fixture.target("2.0.0");
    let mut source = target.source();
    let swap = Arc::new(CorruptingSwap {
        layout: fixture.layout.clone(),
        new_release: target.release_id.clone(),
        old_release: fixture.active.release_id.clone(),
        calls: AtomicUsize::new(0),
    });
    let updater = Updater::with_atomic_swap(
        fixture.layout.clone(),
        fixture.signing.verifying_key(),
        APPLICATION,
        swap.clone(),
    );
    let mut reporter = RecordingReporter::default();

    let report = updater.update(&mut source, MANIFEST_URL, &mut reporter);

    assert_eq!(report.status, UpdateStatus::Failed);
    assert_eq!(report.stage, UpdateStage::Rollback);
    assert!(report.active.is_none());
    assert!(report.message.contains("rollback failed verification"));
    assert_eq!(swap.calls.load(Ordering::SeqCst), 2);
    assert!(updater.inspect().is_err());
    fixture.assert_user_data();
}

#[test]
fn signed_downgrade_is_not_activated() {
    let fixture = Fixture::new();
    let target = fixture.target("0.9.0");
    let mut source = target.source();
    let mut reporter = RecordingReporter::default();

    let report = fixture
        .updater()
        .update(&mut source, MANIFEST_URL, &mut reporter);

    assert_eq!(report.status, UpdateStatus::Unchanged);
    assert_eq!(report.stage, UpdateStage::Complete);
    assert_eq!(report.target, Some(Version::new(0, 9, 0)));
    assert_eq!(report.active.unwrap().version, Version::new(1, 0, 0));
    assert_eq!(
        fs::read_dir(fixture.layout.staging_dir()).unwrap().count(),
        0
    );
    fixture.assert_user_data();
}

#[test]
fn valid_signature_does_not_make_payload_traversal_acceptable() {
    let fixture = Fixture::new();
    let content = b"outside";
    let manifest = ReleaseManifest {
        format: MANIFEST_FORMAT.to_string(),
        application: APPLICATION.to_string(),
        version: Version::new(2, 0, 0),
        files: vec![ReleaseFile {
            path: "../outside".to_string(),
            url: "https://releases.test/outside".to_string(),
            size: content.len() as u64,
            sha256: hex::encode(Sha256::digest(content)),
        }],
    };
    let signed = sign_manifest(&fixture.signing, manifest);
    let mut source = FakeSource {
        responses: BTreeMap::from([(
            MANIFEST_URL.to_string(),
            Response::Complete(serde_json::to_vec(&signed).unwrap()),
        )]),
        ..FakeSource::default()
    };
    let mut reporter = RecordingReporter::default();

    let report = fixture
        .updater()
        .update(&mut source, MANIFEST_URL, &mut reporter);

    assert_eq!(report.status, UpdateStatus::Unchanged);
    assert_eq!(report.stage, UpdateStage::Verify);
    assert!(report.message.contains("invalid payload path"));
    assert!(!fixture.layout.root().join("outside").exists());
    assert_eq!(
        fs::read_dir(fixture.layout.staging_dir()).unwrap().count(),
        0
    );
    fixture.assert_user_data();
}

#[test]
fn inspection_rejects_extra_payload_files() {
    let fixture = Fixture::new();
    fs::write(
        payload_file(
            &fixture.layout,
            &fixture.active.release_id,
            "bin/unexpected.exe",
        ),
        b"unexpected",
    )
    .unwrap();

    let error = fixture.updater().inspect().unwrap_err();

    assert!(matches!(
        error,
        UpdateError::PayloadSet(message) if message.contains("unexpected")
    ));
    fixture.assert_user_data();
}

#[test]
fn transport_failure_preserves_the_verified_active_release() {
    let fixture = Fixture::new();
    let target = fixture.target("2.0.0");
    let mut source = target.source();
    source.responses.insert(
        MANIFEST_URL.to_string(),
        Response::Failure("injected transport failure".to_string()),
    );
    let mut reporter = RecordingReporter::default();

    let report = fixture
        .updater()
        .update(&mut source, MANIFEST_URL, &mut reporter);

    assert_eq!(report.status, UpdateStatus::Unchanged);
    assert_eq!(report.stage, UpdateStage::Download);
    assert_eq!(report.active.unwrap().release_id, fixture.active.release_id);
    fixture.assert_user_data();
}

#[test]
fn failed_health_check_automatically_rolls_back() {
    let fixture = Fixture::new();
    let target = fixture.target("2.0.0");
    let mut source = target.source();
    let health = Arc::new(FailingHealth {
        calls: AtomicUsize::new(0),
    });
    let updater = fixture.updater().with_health_check(health.clone());
    let mut reporter = RecordingReporter::default();

    let report = updater.update(&mut source, MANIFEST_URL, &mut reporter);

    assert_eq!(report.status, UpdateStatus::RolledBack);
    assert!(report.message.contains("health check"));
    assert_eq!(health.calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        updater.inspect().unwrap().release_id,
        fixture.active.release_id
    );
    fixture.assert_user_data();
}

#[test]
fn signed_release_notes_are_reviewed_before_staging() {
    let fixture = Fixture::new();
    let target = make_release(
        &fixture.signing,
        "2.0.0",
        &[
            ("bin/app.exe", &b"new application"[..]),
            (RELEASE_NOTES_PATH, &b"Faster startup\nClearer settings"[..]),
        ],
    );
    let mut source = target.source();
    let consent = Arc::new(RecordingConsent {
        accept: true,
        layout: fixture.layout.clone(),
        seen: Mutex::new(Vec::new()),
    });
    let updater = fixture.updater().with_consent(consent.clone());
    let mut reporter = RecordingReporter::default();

    let report = updater.update(&mut source, MANIFEST_URL, &mut reporter);

    assert_eq!(report.status, UpdateStatus::Updated);
    assert_eq!(
        consent.seen.lock().unwrap().as_slice(),
        &["Faster startup\nClearer settings"]
    );
    fixture.assert_user_data();
}

#[test]
fn declining_release_notes_leaves_the_active_release_unchanged() {
    let fixture = Fixture::new();
    let target = make_release(
        &fixture.signing,
        "2.0.0",
        &[
            ("bin/app.exe", &b"new application"[..]),
            (RELEASE_NOTES_PATH, &b"Faster startup"[..]),
        ],
    );
    let mut source = target.source();
    let consent = Arc::new(RecordingConsent {
        accept: false,
        layout: fixture.layout.clone(),
        seen: Mutex::new(Vec::new()),
    });
    let updater = fixture.updater().with_consent(consent.clone());
    let mut reporter = RecordingReporter::default();

    let report = updater.update(&mut source, MANIFEST_URL, &mut reporter);

    assert_eq!(report.status, UpdateStatus::Unchanged);
    assert_eq!(
        updater.inspect().unwrap().release_id,
        fixture.active.release_id
    );
    assert!(!fixture.layout.release_dir(&target.release_id).exists());
    assert_eq!(consent.seen.lock().unwrap().len(), 1);
    fixture.assert_user_data();
}

#[test]
fn tampered_release_notes_are_rejected_before_consent() {
    let fixture = Fixture::new();
    let target = make_release(
        &fixture.signing,
        "2.0.0",
        &[
            ("bin/app.exe", &b"new application"[..]),
            (RELEASE_NOTES_PATH, &b"Faster startup"[..]),
        ],
    );
    let mut source = target.source();
    let notes = target
        .signed
        .manifest
        .files
        .iter()
        .find(|file| file.path == RELEASE_NOTES_PATH)
        .unwrap();
    source.responses.insert(
        notes.url.clone(),
        Response::Complete(b"tampered notes".to_vec()),
    );
    let consent = Arc::new(RecordingConsent {
        accept: true,
        layout: fixture.layout.clone(),
        seen: Mutex::new(Vec::new()),
    });
    let updater = fixture.updater().with_consent(consent.clone());
    let mut reporter = RecordingReporter::default();

    let report = updater.update(&mut source, MANIFEST_URL, &mut reporter);

    assert_eq!(report.status, UpdateStatus::Unchanged);
    assert_eq!(report.stage, UpdateStage::Verify);
    assert!(report.message.contains("hash mismatch"));
    assert!(consent.seen.lock().unwrap().is_empty());
    fixture.assert_user_data();
}

#[test]
fn third_healthy_version_prunes_only_the_oldest_release() {
    let fixture = Fixture::new();
    let updater = fixture.updater();
    let second = fixture.target("2.0.0");
    let mut second_source = second.source();
    let mut reporter = RecordingReporter::default();
    let first_report = updater.update(&mut second_source, MANIFEST_URL, &mut reporter);
    assert_eq!(first_report.status, UpdateStatus::Updated);
    let third = fixture.target("3.0.0");
    let mut third_source = third.source();

    let second_report = updater.update(&mut third_source, MANIFEST_URL, &mut reporter);

    assert_eq!(second_report.status, UpdateStatus::Updated);
    assert!(!fixture
        .layout
        .release_dir(&fixture.active.release_id)
        .exists());
    assert!(fixture.layout.release_dir(&second.release_id).exists());
    assert!(fixture.layout.release_dir(&third.release_id).exists());
    assert_eq!(updater.inspect().unwrap().release_id, third.release_id);
    fixture.assert_user_data();
}

#[test]
fn valid_delta_installs_through_ranges_without_a_full_file_fetch() {
    let (fixture, target, _) = large_delta_fixture();
    let mut source = target.source();
    add_delta(&mut source, &fixture.signing, &target);
    let mut reporter = RecordingReporter::default();

    let report = fixture
        .updater()
        .update(&mut source, MANIFEST_URL, &mut reporter);

    assert_eq!(report.status, UpdateStatus::Updated);
    assert!(report.message.contains("delta verified"));
    assert!(!source.range_calls.is_empty());
    let file = &target.signed.manifest.files[0];
    assert_eq!(source.full_calls_for(&file.url), 0);
    assert!(reporter
        .events
        .iter()
        .any(|event| matches!(event, UpdateEvent::DeltaVerified { .. })));
    assert_eq!(updater_release(&fixture), target.release_id);
    assert_eq!(
        fs::read_dir(fixture.layout.delta_cache_dir())
            .unwrap()
            .count(),
        0
    );
    fixture.assert_user_data();
}

#[test]
fn missing_delta_sidecar_uses_the_verified_full_path() {
    let fixture = Fixture::new();
    let target = fixture.target("2.0.0");
    let mut source = target.source();
    let mut reporter = RecordingReporter::default();

    let report = fixture
        .updater()
        .update(&mut source, MANIFEST_URL, &mut reporter);

    assert_eq!(report.status, UpdateStatus::Updated);
    assert!(report.message.contains("verified full download"));
    assert!(reporter
        .events
        .iter()
        .any(|event| matches!(event, UpdateEvent::DeltaFallback { .. })));
    for file in &target.signed.manifest.files {
        assert_eq!(source.full_calls_for(&file.url), 1);
    }
    fixture.assert_user_data();
}

#[test]
fn tampered_delta_sidecar_restarts_with_verified_full_download() {
    let (fixture, target, _) = large_delta_fixture();
    let mut source = target.source();
    let bytes = add_delta(&mut source, &fixture.signing, &target);
    let mut envelope: SignedDelta = serde_json::from_slice(&bytes).unwrap();
    envelope.delta.files[0].chunks[0].sha256 = "0".repeat(64);
    source.responses.insert(
        delta_manifest_url(MANIFEST_URL).unwrap(),
        Response::Complete(serde_json::to_vec(&envelope).unwrap()),
    );
    let mut reporter = RecordingReporter::default();

    let report = fixture
        .updater()
        .update(&mut source, MANIFEST_URL, &mut reporter);

    assert_eq!(report.status, UpdateStatus::Updated);
    assert!(report.message.contains("delta unavailable"));
    assert!(source.range_calls.is_empty());
    let file = &target.signed.manifest.files[0];
    assert_eq!(source.full_calls_for(&file.url), 1);
    assert_eq!(updater_release(&fixture), target.release_id);
    fixture.assert_user_data();
}

#[test]
fn valid_delta_with_a_full_only_source_falls_back_per_file() {
    let (fixture, target, _) = large_delta_fixture();
    let mut source = target.source();
    add_delta(&mut source, &fixture.signing, &target);
    source.range_supported = false;
    let mut reporter = RecordingReporter::default();

    let report = fixture
        .updater()
        .update(&mut source, MANIFEST_URL, &mut reporter);

    assert_eq!(report.status, UpdateStatus::Updated);
    assert!(!source.range_calls.is_empty());
    assert!(report
        .message
        .contains("full download used for bin/app.exe"));
    let file = &target.signed.manifest.files[0];
    assert_eq!(source.full_calls_for(&file.url), 1);
    assert_eq!(updater_release(&fixture), target.release_id);
    assert_eq!(
        fs::read_dir(fixture.layout.delta_cache_dir())
            .unwrap()
            .count(),
        0
    );
    fixture.assert_user_data();
}

#[test]
fn range_ignoring_source_is_rejected_and_uses_verified_full_fallback() {
    let (fixture, target, _) = large_delta_fixture();
    let mut source = target.source();
    add_delta(&mut source, &fixture.signing, &target);
    source.ignore_ranges = true;
    let mut reporter = RecordingReporter::default();

    let report = fixture
        .updater()
        .update(&mut source, MANIFEST_URL, &mut reporter);

    assert_eq!(report.status, UpdateStatus::Updated);
    assert!(report
        .message
        .contains("full download used for bin/app.exe"));
    let file = &target.signed.manifest.files[0];
    assert_eq!(source.full_calls_for(&file.url), 1);
    assert_eq!(updater_release(&fixture), target.release_id);
    fixture.assert_user_data();
}

#[test]
fn real_update_resumes_verified_chunks_after_a_failed_attempt() {
    let (fixture, target, new_bytes) = large_delta_fixture();
    let updater = fixture.updater();
    let mut source = target.source();
    add_delta(&mut source, &fixture.signing, &target);
    let file = &target.signed.manifest.files[0];
    source.full_failures.insert(file.url.clone());
    source.fail_range_from = Some(2);
    let mut reporter = RecordingReporter::default();

    let first = updater.update(&mut source, MANIFEST_URL, &mut reporter);

    assert_eq!(first.status, UpdateStatus::Unchanged);
    assert_eq!(updater_release(&fixture), fixture.active.release_id);
    assert_eq!(source.range_calls.len(), 3);
    assert_eq!(source.full_calls_for(&file.url), 2);
    let completed = source.range_calls[0].clone();
    assert_eq!(
        fs::read_dir(fixture.layout.delta_cache_dir())
            .unwrap()
            .count(),
        1
    );
    let target_cache = fixture.layout.delta_cache_dir().join(&target.release_id);
    assert!(fs::read_dir(target_cache).unwrap().count() > 0);

    source.fail_range_from = None;
    source.full_failures.remove(&file.url);
    source
        .responses
        .insert(file.url.clone(), Response::Complete(new_bytes));
    let full_calls_before = source.full_calls_for(&file.url);
    let range_calls_before = source.range_calls.len();
    let second = updater.update(&mut source, MANIFEST_URL, &mut reporter);

    assert_eq!(second.status, UpdateStatus::Updated);
    assert!(second.message.contains("delta verified"));
    assert_eq!(source.full_calls_for(&file.url), full_calls_before);
    assert!(source.range_calls.len() > range_calls_before);
    assert!(!source.range_calls[range_calls_before..].contains(&completed));
    assert_eq!(updater_release(&fixture), target.release_id);
    assert_eq!(
        fs::read_dir(fixture.layout.delta_cache_dir())
            .unwrap()
            .count(),
        0
    );
    fixture.assert_user_data();
}

fn updater_release(fixture: &Fixture) -> String {
    fixture.updater().inspect().unwrap().release_id
}

fn large_delta_fixture() -> (Fixture, FakeRelease, Vec<u8>) {
    let mut fixture = Fixture::new();
    let old_bytes = delta_sample();
    let active = make_release(
        &fixture.signing,
        "1.5.0",
        &[("bin/app.exe", old_bytes.as_slice())],
    );
    install_release(&fixture.layout, &active);
    fixture.active = active;
    let new_bytes = delta_changed_sample();
    let target = make_release(
        &fixture.signing,
        "2.0.0",
        &[("bin/app.exe", new_bytes.as_slice())],
    );
    (fixture, target, new_bytes)
}

fn add_delta(source: &mut FakeSource, signing: &SigningKey, release: &FakeRelease) -> Vec<u8> {
    let params = ChunkParams {
        min_size: 64,
        avg_size: 256,
        max_size: 1024,
    };
    let files = release
        .signed
        .manifest
        .files
        .iter()
        .map(|file| {
            DeltaFile::from_bytes_and_url(
                &file.path,
                &release.contents[&file.path],
                params,
                &file.url,
            )
            .unwrap()
        })
        .collect();
    let delta = DeltaManifest {
        format: DELTA_FORMAT.to_string(),
        release_id: release.release_id.clone(),
        application: APPLICATION.to_string(),
        version: release.signed.manifest.version.clone(),
        files,
    };
    let canonical = serde_json::to_vec(&delta).unwrap();
    let signature: Signature = signing.sign(&canonical);
    let envelope = SignedDelta {
        delta,
        signature: hex::encode(signature.to_bytes()),
    };
    let bytes = serde_json::to_vec(&envelope).unwrap();
    source.responses.insert(
        delta_manifest_url(MANIFEST_URL).unwrap(),
        Response::Complete(bytes.clone()),
    );
    bytes
}

fn delta_sample() -> Vec<u8> {
    (0..8192)
        .map(|index| ((index * 31 + index / 7) % 251) as u8)
        .collect()
}

fn delta_changed_sample() -> Vec<u8> {
    let mut bytes = delta_sample();
    bytes.splice(1000..1000, [9; 17]);
    bytes.splice(5000..5000, [7; 23]);
    bytes
}

fn make_release(signing: &SigningKey, version: &str, files: &[(&str, &[u8])]) -> FakeRelease {
    let mut files = files.to_vec();
    files.sort_by(|left, right| left.0.cmp(right.0));
    let contents: BTreeMap<String, Vec<u8>> = files
        .iter()
        .map(|(path, bytes)| (path.to_string(), bytes.to_vec()))
        .collect();
    let manifest = ReleaseManifest {
        format: MANIFEST_FORMAT.to_string(),
        application: APPLICATION.to_string(),
        version: Version::parse(version).unwrap(),
        files: files
            .iter()
            .map(|(path, bytes)| ReleaseFile {
                path: path.to_string(),
                url: format!("https://releases.test/{version}/{path}"),
                size: bytes.len() as u64,
                sha256: hex::encode(Sha256::digest(bytes)),
            })
            .collect(),
    };
    let signed = sign_manifest(signing, manifest);
    let bytes = serde_json::to_vec(&signed).unwrap();
    let verified = verify_release(&bytes, &signing.verifying_key(), APPLICATION).unwrap();
    FakeRelease {
        signed,
        bytes,
        contents,
        release_id: verified.release_id().to_string(),
    }
}

fn sign_manifest(signing: &SigningKey, manifest: ReleaseManifest) -> SignedRelease {
    let canonical = serde_json::to_vec(&manifest).unwrap();
    let signature: Signature = signing.sign(&canonical);
    SignedRelease {
        manifest,
        signature: hex::encode(signature.to_bytes()),
    }
}

fn install_release(layout: &Layout, release: &FakeRelease) {
    let release_dir = layout.release_dir(&release.release_id);
    fs::create_dir_all(release_dir.join("payload")).unwrap();
    fs::write(release_dir.join("release.json"), &release.bytes).unwrap();
    for file in &release.signed.manifest.files {
        let path = payload_file(layout, &release.release_id, &file.path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, &release.contents[&file.path]).unwrap();
    }
    let pointer = format!(
        "{{\"format\":\"app-current-v1\",\"release\":\"{}\"}}",
        release.release_id
    );
    fs::write(layout.current_file(), pointer).unwrap();
}

fn payload_file(layout: &Layout, release_id: &str, relative: &str) -> PathBuf {
    relative.split('/').fold(
        layout.release_dir(release_id).join("payload"),
        |path, segment| path.join(segment),
    )
}
