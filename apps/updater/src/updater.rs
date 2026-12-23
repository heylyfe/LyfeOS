use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use ed25519_dalek::VerifyingKey;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::delta::{
    delta_manifest_url, download_files, plan_delta, verify_delta, DownloadOptions, DownloadReport,
    OldFile, VerifiedDelta, MAX_DELTA_BYTES,
};
use crate::error::{io_error, DownloadError, UpdateError};
use crate::health::{HealthCheck, PayloadHealth};
use crate::layout::{ensure_directory, valid_release_id, Layout};
use crate::manifest::{
    validate_https_url, verify_release, ReleaseManifest, VerifiedRelease, MAX_MANIFEST_BYTES,
};
use crate::notes::{
    NoopConsent, ReleaseNotes, UpdateConsent, MAX_RELEASE_NOTES_BYTES, RELEASE_NOTES_PATH,
};
use crate::retention::{ReleaseUsage, RetentionPolicy, RetentionReport};
use crate::swap::{sync_directory, AtomicSwap, OsAtomicSwap};

static NEXT_OPERATION_ID: AtomicU64 = AtomicU64::new(1);
const CURRENT_FORMAT: &str = "app-current-v1";
const MAX_CURRENT_BYTES: u64 = 4096;

pub trait ReleaseSource {
    fn fetch(&mut self, url: &str, output: &mut dyn Write) -> Result<(), DownloadError>;

    fn fetch_range(
        &mut self,
        _url: &str,
        _offset: u64,
        _length: u64,
        _output: &mut dyn Write,
    ) -> Result<(), DownloadError> {
        Err(DownloadError::new(
            "range requests are not supported by this release source",
        ))
    }
}

pub trait UpdateReporter {
    fn publish(&mut self, event: UpdateEvent);
}

#[derive(Debug, Default)]
pub struct NoopReporter;

impl UpdateReporter for NoopReporter {
    fn publish(&mut self, _event: UpdateEvent) {}
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateEvent {
    Checking,
    ManifestVerified { version: Version },
    Downloading { path: String, expected_bytes: u64 },
    FileVerified { path: String, bytes: u64 },
    DeltaVerified { files: usize, chunks: usize },
    DeltaFallback { reason: String },
    Activating { version: Version },
    RollingBack { version: Version },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateStatus {
    Updated,
    Unchanged,
    RolledBack,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateStage {
    Check,
    Download,
    Verify,
    Activate,
    Rollback,
    Complete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallState {
    pub application: String,
    pub version: Version,
    pub release_id: String,
    pub file_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateReport {
    pub status: UpdateStatus,
    pub stage: UpdateStage,
    pub active: Option<InstallState>,
    pub target: Option<Version>,
    pub message: String,
}

pub struct Updater {
    layout: Layout,
    verifying_key: VerifyingKey,
    application: String,
    swap: Arc<dyn AtomicSwap>,
    health: Arc<dyn HealthCheck>,
    consent: Arc<dyn UpdateConsent>,
    retention: RetentionPolicy,
}

impl Updater {
    pub fn new(
        layout: Layout,
        verifying_key: VerifyingKey,
        application: impl Into<String>,
    ) -> Self {
        Self::with_atomic_swap(layout, verifying_key, application, Arc::new(OsAtomicSwap))
    }

    pub fn with_atomic_swap(
        layout: Layout,
        verifying_key: VerifyingKey,
        application: impl Into<String>,
        swap: Arc<dyn AtomicSwap>,
    ) -> Self {
        Self {
            layout,
            verifying_key,
            application: application.into(),
            swap,
            health: Arc::new(PayloadHealth),
            consent: Arc::new(NoopConsent),
            retention: RetentionPolicy::default(),
        }
    }

    pub fn with_health_check(mut self, health: Arc<dyn HealthCheck>) -> Self {
        self.health = health;
        self
    }

    pub fn with_consent(mut self, consent: Arc<dyn UpdateConsent>) -> Self {
        self.consent = consent;
        self
    }

    pub fn with_retention_policy(mut self, retention: RetentionPolicy) -> Self {
        self.retention = retention;
        self
    }

    pub fn initialize(&self) -> Result<(), UpdateError> {
        self.layout.initialize()
    }

    pub fn inspect(&self) -> Result<InstallState, UpdateError> {
        let pointer = self.read_current()?;
        self.inspect_release(&pointer.release)
    }

    /// The newest kept release that is older than the active one: what
    /// [`Updater::rollback_to`] can go back to. Its files are checked then.
    pub fn previous(&self) -> Result<Option<(String, Version)>, UpdateError> {
        let active = self.inspect()?.version;
        let releases = self.layout.releases_dir();
        let entries = fs::read_dir(&releases)
            .map_err(|error| io_error("reading kept releases", &releases, error))?;
        Ok(entries
            .flatten()
            .filter_map(|entry| {
                let id = entry.file_name().into_string().ok()?;
                let version = self.verified_release(&id).ok()?.manifest().version.clone();
                (version < active).then_some((id, version))
            })
            .max_by(|a, b| a.1.cmp(&b.1)))
    }

    pub fn rollback_to(
        &self,
        release_id: &str,
        reporter: &mut dyn UpdateReporter,
    ) -> Result<InstallState, UpdateError> {
        let previous = self.inspect_release(release_id)?;
        self.rollback(&previous, reporter)
    }

    pub fn update(
        &self,
        source: &mut dyn ReleaseSource,
        manifest_url: &str,
        reporter: &mut dyn UpdateReporter,
    ) -> UpdateReport {
        reporter.publish(UpdateEvent::Checking);
        if let Err(error) = self.layout.initialize() {
            return UpdateReport {
                status: UpdateStatus::Failed,
                stage: UpdateStage::Check,
                active: None,
                target: None,
                message: error.to_string(),
            };
        }

        let current = match self.inspect() {
            Ok(current) => current,
            Err(error) => {
                return UpdateReport {
                    status: UpdateStatus::Failed,
                    stage: UpdateStage::Check,
                    active: None,
                    target: None,
                    message: error.to_string(),
                }
            }
        };

        let target = match self.fetch_manifest(source, manifest_url) {
            Ok(target) => target,
            Err(failure) => {
                return self.unchanged_after_failure(current, None, failure);
            }
        };
        let target_version = target.manifest().version.clone();
        reporter.publish(UpdateEvent::ManifestVerified {
            version: target_version.clone(),
        });

        if target_version <= current.version {
            return UpdateReport {
                status: UpdateStatus::Unchanged,
                stage: UpdateStage::Complete,
                active: Some(current),
                target: Some(target_version),
                message: "the verified target is not newer than the active release".to_string(),
            };
        }

        let notes = match self.fetch_release_notes(source, &target) {
            Ok(notes) => notes,
            Err(failure) => {
                return self.unchanged_after_failure(current, Some(target_version), failure);
            }
        };
        match self.consent.review(notes.as_ref()) {
            Ok(true) => {}
            Ok(false) => {
                return self.unchanged_after_failure(
                    current,
                    Some(target_version),
                    StageFailure::new(
                        UpdateStage::Check,
                        UpdateError::Consent("user declined the release notes".to_string()),
                    ),
                );
            }
            Err(error) => {
                return self.unchanged_after_failure(
                    current,
                    Some(target_version),
                    StageFailure::new(UpdateStage::Check, UpdateError::Consent(error)),
                );
            }
        }

        let staging = match self.stage_release(source, manifest_url, &current, &target, reporter) {
            Ok(staging) => staging,
            Err(failure) => {
                return self.unchanged_after_failure(current, Some(target_version), failure);
            }
        };

        reporter.publish(UpdateEvent::Activating {
            version: target_version.clone(),
        });
        if let Err(error) = self.activate(target.release_id()) {
            return self.rollback_after_failure(&current, target_version, error, reporter);
        }

        match self.inspect() {
            Ok(active)
                if active.release_id == target.release_id() && active.version == target_version =>
            {
                if let Err(error) = self.health.check(&active) {
                    return self.rollback_after_failure(
                        &current,
                        target_version,
                        UpdateError::HealthCheck(error),
                        reporter,
                    );
                }
                let mut message =
                    "target release is active, verified, and passed the configured health check"
                        .to_string();
                message.push_str("; ");
                message.push_str(&staging.message());
                if let Err(error) = self.clear_delta_cache() {
                    message.push_str(&format!("; delta cache cleanup deferred: {error}"));
                }
                match self.apply_retention(Some(&current.release_id)) {
                    Ok(report) => {
                        if !report.deleted.is_empty() || report.over_cap_bytes > 0 {
                            message.push_str(&format!(
                                "; retention deleted {} old release(s), retained {} bytes, over cap by {} bytes",
                                report.deleted.len(), report.retained_bytes, report.over_cap_bytes
                            ));
                        }
                    }
                    Err(error) => message.push_str(&format!("; retention deferred: {error}")),
                }
                UpdateReport {
                    status: UpdateStatus::Updated,
                    stage: UpdateStage::Complete,
                    active: Some(active),
                    target: Some(target_version),
                    message,
                }
            }
            Ok(active) => {
                let error = UpdateError::InvalidState(format!(
                    "activation produced release {} version {}, expected release {} version {}",
                    active.release_id,
                    active.version,
                    target.release_id(),
                    target_version
                ));
                self.rollback_after_failure(&current, target_version, error, reporter)
            }
            Err(error) => self.rollback_after_failure(&current, target_version, error, reporter),
        }
    }

    fn fetch_release_notes(
        &self,
        source: &mut dyn ReleaseSource,
        target: &VerifiedRelease,
    ) -> Result<Option<ReleaseNotes>, StageFailure> {
        let Some(file) = target
            .manifest()
            .files
            .iter()
            .find(|file| file.path == RELEASE_NOTES_PATH)
        else {
            return Ok(None);
        };
        if file.size > MAX_RELEASE_NOTES_BYTES {
            return Err(StageFailure::new(
                UpdateStage::Verify,
                UpdateError::InvalidManifest(format!(
                    "release notes exceed {MAX_RELEASE_NOTES_BYTES} bytes"
                )),
            ));
        }
        let mut writer = LimitedWriter::new(Vec::new(), MAX_RELEASE_NOTES_BYTES);
        source.fetch(&file.url, &mut writer).map_err(|error| {
            StageFailure::new(
                UpdateStage::Download,
                UpdateError::Download {
                    message: error.to_string(),
                },
            )
        })?;
        if writer.written != file.size {
            return Err(StageFailure::new(
                UpdateStage::Verify,
                UpdateError::SizeMismatch {
                    path: file.path.clone(),
                    expected: file.size,
                    actual: writer.written,
                },
            ));
        }
        let actual_hash = hex::encode(writer.hasher.clone().finalize());
        if actual_hash != file.sha256 {
            return Err(StageFailure::new(
                UpdateStage::Verify,
                UpdateError::HashMismatch {
                    path: file.path.clone(),
                    expected: file.sha256.clone(),
                    actual: actual_hash,
                },
            ));
        }
        let bytes = writer.into_inner();
        ReleaseNotes::from_bytes(&bytes).map(Some).map_err(|error| {
            StageFailure::new(
                UpdateStage::Verify,
                UpdateError::InvalidManifest(error.to_string()),
            )
        })
    }

    pub fn apply_retention(&self, previous: Option<&str>) -> Result<RetentionReport, UpdateError> {
        let active = self.inspect()?;
        let entries = fs::read_dir(self.layout.releases_dir()).map_err(|error| {
            io_error(
                "reading releases for retention",
                &self.layout.releases_dir(),
                error,
            )
        })?;
        let mut releases = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| {
                io_error(
                    "reading release entry for retention",
                    &self.layout.releases_dir(),
                    error,
                )
            })?;
            let name = entry.file_name();
            let Some(release_id) = name.to_str() else {
                continue;
            };
            if !valid_release_id(release_id) {
                continue;
            }
            let state = self.inspect_release(release_id)?;
            let modified = entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .map_err(|error| {
                    io_error("reading release modification time", &entry.path(), error)
                })?
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            releases.push(ReleaseUsage {
                release_id: release_id.to_string(),
                version: state.version,
                total_bytes: state.total_bytes,
                modified_unix: modified,
            });
        }
        let plan = self
            .retention
            .plan(&active.release_id, previous, &releases)
            .map_err(|error| UpdateError::Retention(error.to_string()))?;
        self.retention
            .apply(
                &self.layout.releases_dir(),
                &active.release_id,
                previous,
                &plan,
            )
            .map_err(|error| UpdateError::Retention(error.to_string()))
    }

    fn fetch_manifest(
        &self,
        source: &mut dyn ReleaseSource,
        manifest_url: &str,
    ) -> Result<VerifiedRelease, StageFailure> {
        validate_https_url(manifest_url)
            .map_err(UpdateError::InvalidUrl)
            .map_err(|error| StageFailure::new(UpdateStage::Check, error))?;
        let mut writer = LimitedWriter::new(Vec::new(), MAX_MANIFEST_BYTES);
        source.fetch(manifest_url, &mut writer).map_err(|error| {
            StageFailure::new(
                UpdateStage::Download,
                UpdateError::Download {
                    message: error.to_string(),
                },
            )
        })?;
        let bytes = writer.into_inner();
        verify_release(&bytes, &self.verifying_key, &self.application)
            .map_err(|error| StageFailure::new(UpdateStage::Verify, error))
    }

    fn stage_release(
        &self,
        source: &mut dyn ReleaseSource,
        manifest_url: &str,
        current: &InstallState,
        target: &VerifiedRelease,
        reporter: &mut dyn UpdateReporter,
    ) -> Result<StageReport, StageFailure> {
        let mut staging = self
            .create_staging()
            .map_err(|error| StageFailure::new(UpdateStage::Download, error))?;
        let payload = staging.path.join("payload");
        let parts = staging.path.join("parts");
        ensure_directory(&payload)
            .and_then(|_| ensure_directory(&parts))
            .map_err(|error| StageFailure::new(UpdateStage::Download, error))?;

        let envelope = target
            .encode()
            .map_err(|error| StageFailure::new(UpdateStage::Verify, error))?;
        write_new_file(&staging.path.join("release.json"), &envelope)
            .map_err(|error| StageFailure::new(UpdateStage::Download, error))?;

        let (download, delta_used, fallback_reason) =
            match self.stage_delta(source, manifest_url, current, target, &payload, reporter) {
                Ok(download) => (download, true, None),
                Err(failure) => {
                    let reason = failure.error.to_string();
                    reporter.publish(UpdateEvent::DeltaFallback {
                        reason: reason.clone(),
                    });
                    Self::reset_download_directory(&payload)?;
                    Self::reset_download_directory(&parts)?;
                    let download = self.stage_full(source, target, &payload, &parts, reporter)?;
                    (download, false, Some(reason))
                }
            };

        fs::remove_dir_all(&parts)
            .map_err(|error| io_error("removing empty part directory", &parts, error))
            .map_err(|error| StageFailure::new(UpdateStage::Download, error))?;
        self.finish_staging(&mut staging, target)?;
        Ok(StageReport {
            download,
            delta_used,
            fallback_reason,
        })
    }

    fn stage_delta(
        &self,
        source: &mut dyn ReleaseSource,
        manifest_url: &str,
        current: &InstallState,
        target: &VerifiedRelease,
        payload: &Path,
        reporter: &mut dyn UpdateReporter,
    ) -> Result<DownloadReport, StageFailure> {
        let delta = self.fetch_delta(source, manifest_url, target)?;
        let chunks = delta
            .manifest()
            .files
            .iter()
            .map(|file| file.chunks.len())
            .sum();
        reporter.publish(UpdateEvent::DeltaVerified {
            files: delta.manifest().files.len(),
            chunks,
        });
        let cache = self
            .prepare_delta_cache(target.release_id())
            .map_err(|error| StageFailure::new(UpdateStage::Download, error))?;
        let current_release = self
            .verified_release(&current.release_id)
            .map_err(|error| StageFailure::new(UpdateStage::Verify, error))?;
        let current_payload = self.layout.release_dir(&current.release_id).join("payload");
        let old_files: Vec<OldFile> = current_release
            .manifest()
            .files
            .iter()
            .map(|file| {
                OldFile::from_file(
                    file.path.clone(),
                    payload_path(&current_payload, &file.path),
                )
            })
            .collect();
        let plan = plan_delta(&old_files, &delta)
            .map_err(|error| delta_failure(UpdateStage::Verify, error))?;
        for file in &target.manifest().files {
            reporter.publish(UpdateEvent::Downloading {
                path: file.path.clone(),
                expected_bytes: file.size,
            });
        }
        let report = download_files(
            &plan,
            &old_files,
            payload,
            &cache,
            source,
            DownloadOptions::default(),
        )
        .map_err(|error| delta_failure(UpdateStage::Download, error))?;
        for file in &target.manifest().files {
            reporter.publish(UpdateEvent::FileVerified {
                path: file.path.clone(),
                bytes: file.size,
            });
        }
        for path in &report.full_fallbacks {
            reporter.publish(UpdateEvent::DeltaFallback {
                reason: format!("verified full file used for {path}"),
            });
        }
        Ok(report)
    }

    fn fetch_delta(
        &self,
        source: &mut dyn ReleaseSource,
        manifest_url: &str,
        target: &VerifiedRelease,
    ) -> Result<VerifiedDelta, StageFailure> {
        let url = delta_manifest_url(manifest_url)
            .map_err(|error| delta_failure(UpdateStage::Check, error))?;
        let mut writer = LimitedWriter::new(Vec::new(), MAX_DELTA_BYTES as u64);
        source.fetch(&url, &mut writer).map_err(|error| {
            StageFailure::new(
                UpdateStage::Download,
                UpdateError::Download {
                    message: error.to_string(),
                },
            )
        })?;
        verify_delta(&writer.into_inner(), &self.verifying_key, target)
            .map_err(|error| delta_failure(UpdateStage::Verify, error))
    }

    fn stage_full(
        &self,
        source: &mut dyn ReleaseSource,
        target: &VerifiedRelease,
        payload: &Path,
        parts: &Path,
        reporter: &mut dyn UpdateReporter,
    ) -> Result<DownloadReport, StageFailure> {
        let mut report = DownloadReport::default();
        for (index, file) in target.manifest().files.iter().enumerate() {
            reporter.publish(UpdateEvent::Downloading {
                path: file.path.clone(),
                expected_bytes: file.size,
            });
            let part = parts.join(format!("{index}.part"));
            self.download_file(source, &part, file)?;
            let destination = payload_path(payload, &file.path);
            if let Some(parent) = destination.parent() {
                ensure_directory(parent)
                    .map_err(|error| StageFailure::new(UpdateStage::Download, error))?;
            }
            fs::rename(&part, &destination)
                .map_err(|error| io_error("moving verified payload into staging", &part, error))
                .map_err(|error| StageFailure::new(UpdateStage::Download, error))?;
            report.downloaded_bytes = report.downloaded_bytes.saturating_add(file.size);
            reporter.publish(UpdateEvent::FileVerified {
                path: file.path.clone(),
                bytes: file.size,
            });
        }
        Ok(report)
    }

    fn reset_download_directory(path: &Path) -> Result<(), StageFailure> {
        match fs::symlink_metadata(path) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() || !metadata.is_dir() {
                    return Err(StageFailure::new(
                        UpdateStage::Download,
                        UpdateError::InvalidState(format!(
                            "{} is not a real directory",
                            path.display()
                        )),
                    ));
                }
                fs::remove_dir_all(path)
                    .map_err(|error| io_error("resetting download directory", path, error))
                    .map_err(|error| StageFailure::new(UpdateStage::Download, error))?;
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                return Err(StageFailure::new(
                    UpdateStage::Download,
                    io_error("inspecting download directory", path, error),
                ));
            }
        }
        ensure_directory(path).map_err(|error| StageFailure::new(UpdateStage::Download, error))
    }

    fn finish_staging(
        &self,
        staging: &mut StagingGuard,
        target: &VerifiedRelease,
    ) -> Result<(), StageFailure> {
        self.inspect_release_dir(&staging.path, target.release_id())
            .map_err(|error| StageFailure::new(UpdateStage::Verify, error))?;

        let final_dir = self.layout.release_dir(target.release_id());
        match fs::symlink_metadata(&final_dir) {
            Ok(_) => {
                self.inspect_release_dir(&final_dir, target.release_id())
                    .map_err(|error| StageFailure::new(UpdateStage::Verify, error))?;
                return Ok(());
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                return Err(StageFailure::new(
                    UpdateStage::Download,
                    io_error("inspecting final release directory", &final_dir, error),
                ));
            }
        }

        fs::rename(&staging.path, &final_dir)
            .map_err(|error| io_error("finalizing staged release", &staging.path, error))
            .map_err(|error| StageFailure::new(UpdateStage::Download, error))?;
        staging.armed = false;
        sync_directory(&self.layout.releases_dir())
            .map_err(|error| {
                io_error(
                    "syncing releases directory",
                    &self.layout.releases_dir(),
                    error,
                )
            })
            .map_err(|error| StageFailure::new(UpdateStage::Download, error))?;
        Ok(())
    }

    fn prepare_delta_cache(&self, release_id: &str) -> Result<PathBuf, UpdateError> {
        let entries = self.delta_cache_entries()?;
        for (name, path) in &entries {
            if name != release_id {
                fs::remove_dir_all(path)
                    .map_err(|error| io_error("pruning old delta cache", path, error))?;
            }
        }
        let cache = self.layout.delta_cache_dir().join(release_id);
        ensure_directory(&cache)?;
        Ok(cache)
    }

    fn clear_delta_cache(&self) -> Result<(), UpdateError> {
        for (_, path) in self.delta_cache_entries()? {
            fs::remove_dir_all(&path)
                .map_err(|error| io_error("clearing delta cache", &path, error))?;
        }
        Ok(())
    }

    fn delta_cache_entries(&self) -> Result<Vec<(String, PathBuf)>, UpdateError> {
        let root = self.layout.delta_cache_dir();
        ensure_directory(&root)?;
        let entries =
            fs::read_dir(&root).map_err(|error| io_error("reading delta cache", &root, error))?;
        let mut caches = Vec::new();
        for entry in entries {
            let entry =
                entry.map_err(|error| io_error("reading delta cache entry", &root, error))?;
            let name = entry.file_name().into_string().map_err(|_| {
                UpdateError::InvalidState("delta cache name is not UTF-8".to_string())
            })?;
            if !valid_release_id(&name) {
                return Err(UpdateError::InvalidState(format!(
                    "invalid delta cache entry {}",
                    entry.path().display()
                )));
            }
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path)
                .map_err(|error| io_error("inspecting delta cache entry", &path, error))?;
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                return Err(UpdateError::InvalidState(format!(
                    "delta cache entry is not a real directory: {}",
                    path.display()
                )));
            }
            caches.push((name, path));
        }
        Ok(caches)
    }

    fn verified_release(&self, release_id: &str) -> Result<VerifiedRelease, UpdateError> {
        if !valid_release_id(release_id) {
            return Err(UpdateError::InvalidState("invalid release ID".to_string()));
        }
        let release_dir = self.layout.release_dir(release_id);
        ensure_directory(&release_dir)?;
        let manifest_path = release_dir.join("release.json");
        let bytes = read_limited(&manifest_path, MAX_MANIFEST_BYTES)?;
        let verified = verify_release(&bytes, &self.verifying_key, &self.application)?;
        if verified.release_id() != release_id {
            return Err(UpdateError::InvalidState(format!(
                "release ID mismatch: expected {release_id}, found {}",
                verified.release_id()
            )));
        }
        Ok(verified)
    }

    fn download_file(
        &self,
        source: &mut dyn ReleaseSource,
        part: &Path,
        file: &crate::ReleaseFile,
    ) -> Result<(), StageFailure> {
        let output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(part)
            .map_err(|error| io_error("creating part file", part, error))
            .map_err(|error| StageFailure::new(UpdateStage::Download, error))?;
        let mut writer = LimitedWriter::new(output, file.size);
        source.fetch(&file.url, &mut writer).map_err(|error| {
            StageFailure::new(
                UpdateStage::Download,
                UpdateError::Download {
                    message: error.to_string(),
                },
            )
        })?;
        writer
            .inner
            .sync_all()
            .map_err(|error| io_error("syncing part file", part, error))
            .map_err(|error| StageFailure::new(UpdateStage::Download, error))?;

        if writer.written != file.size {
            return Err(StageFailure::new(
                UpdateStage::Verify,
                UpdateError::SizeMismatch {
                    path: file.path.clone(),
                    expected: file.size,
                    actual: writer.written,
                },
            ));
        }
        let actual_hash = hex::encode(writer.hasher.clone().finalize());
        if actual_hash != file.sha256 {
            return Err(StageFailure::new(
                UpdateStage::Verify,
                UpdateError::HashMismatch {
                    path: file.path.clone(),
                    expected: file.sha256.clone(),
                    actual: actual_hash,
                },
            ));
        }
        Ok(())
    }

    fn activate(&self, release_id: &str) -> Result<(), UpdateError> {
        let temporary = self.write_current_temp(release_id)?;
        let current = self.layout.current_file();
        if let Err(error) = self.swap.replace(&temporary, &current) {
            let _ = fs::remove_file(&temporary);
            return Err(UpdateError::Swap(error));
        }
        sync_directory(self.layout.root())
            .map_err(|error| io_error("syncing state root", self.layout.root(), error))?;
        Ok(())
    }

    fn rollback(
        &self,
        previous: &InstallState,
        reporter: &mut dyn UpdateReporter,
    ) -> Result<InstallState, UpdateError> {
        reporter.publish(UpdateEvent::RollingBack {
            version: previous.version.clone(),
        });
        self.activate(&previous.release_id)?;
        let active = self.inspect()?;
        if active.release_id != previous.release_id || active.version != previous.version {
            return Err(UpdateError::InvalidState(format!(
                "rollback produced release {} version {}, expected release {} version {}",
                active.release_id, active.version, previous.release_id, previous.version
            )));
        }
        Ok(active)
    }

    fn rollback_after_failure(
        &self,
        previous: &InstallState,
        target: Version,
        activation_error: UpdateError,
        reporter: &mut dyn UpdateReporter,
    ) -> UpdateReport {
        match self.rollback(previous, reporter) {
            Ok(active) => UpdateReport {
                status: UpdateStatus::RolledBack,
                stage: UpdateStage::Rollback,
                active: Some(active.clone()),
                target: Some(target),
                message: format!(
                    "{activation_error}; rollback verified active version {}",
                    active.version
                ),
            },
            Err(rollback_error) => {
                let active = self.inspect().ok();
                UpdateReport {
                    status: UpdateStatus::Failed,
                    stage: UpdateStage::Rollback,
                    active,
                    target: Some(target),
                    message: format!(
                        "{activation_error}; rollback failed verification: {rollback_error}"
                    ),
                }
            }
        }
    }

    fn unchanged_after_failure(
        &self,
        previous: InstallState,
        target: Option<Version>,
        failure: StageFailure,
    ) -> UpdateReport {
        let message = failure.error.to_string();
        match self.inspect() {
            Ok(active) if active.release_id == previous.release_id => UpdateReport {
                status: UpdateStatus::Unchanged,
                stage: failure.stage,
                active: Some(active),
                target,
                message,
            },
            Ok(active) => UpdateReport {
                status: UpdateStatus::Failed,
                stage: failure.stage,
                active: Some(active),
                target,
                message: format!("{message}; active release changed unexpectedly"),
            },
            Err(inspection_error) => UpdateReport {
                status: UpdateStatus::Failed,
                stage: failure.stage,
                active: None,
                target,
                message: format!("{message}; active state verification failed: {inspection_error}"),
            },
        }
    }

    fn read_current(&self) -> Result<CurrentPointer, UpdateError> {
        let path = self.layout.current_file();
        let bytes = read_limited(&path, MAX_CURRENT_BYTES)?;
        let pointer: CurrentPointer = serde_json::from_slice(&bytes)
            .map_err(|error| UpdateError::InvalidState(error.to_string()))?;
        if pointer.format != CURRENT_FORMAT || !valid_release_id(&pointer.release) {
            return Err(UpdateError::InvalidState(
                "current pointer has an invalid format or release ID".to_string(),
            ));
        }
        Ok(pointer)
    }

    fn write_current_temp(&self, release_id: &str) -> Result<PathBuf, UpdateError> {
        if !valid_release_id(release_id) {
            return Err(UpdateError::InvalidState(
                "refusing to activate an invalid release ID".to_string(),
            ));
        }
        let pointer = CurrentPointer {
            format: CURRENT_FORMAT.to_string(),
            release: release_id.to_string(),
        };
        let bytes = serde_json::to_vec(&pointer)
            .map_err(|error| UpdateError::InvalidState(error.to_string()))?;

        for _ in 0..100 {
            let path = self.layout.root().join(format!(
                ".current-{}-{}.tmp",
                std::process::id(),
                next_operation_id()
            ));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut file) => {
                    if let Err(error) = file.write_all(&bytes).and_then(|_| file.sync_all()) {
                        let _ = fs::remove_file(&path);
                        return Err(io_error("writing current pointer", &path, error));
                    }
                    return Ok(path);
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(io_error("creating current pointer", &path, error)),
            }
        }
        Err(UpdateError::InvalidState(
            "could not allocate a unique current pointer".to_string(),
        ))
    }

    fn create_staging(&self) -> Result<StagingGuard, UpdateError> {
        for _ in 0..100 {
            let path = self.layout.staging_dir().join(format!(
                "{}-{}",
                std::process::id(),
                next_operation_id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(StagingGuard { path, armed: true }),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(io_error("creating staging directory", &path, error)),
            }
        }
        Err(UpdateError::InvalidState(
            "could not allocate a unique staging directory".to_string(),
        ))
    }

    fn inspect_release(&self, release_id: &str) -> Result<InstallState, UpdateError> {
        if !valid_release_id(release_id) {
            return Err(UpdateError::InvalidState("invalid release ID".to_string()));
        }
        self.inspect_release_dir(&self.layout.release_dir(release_id), release_id)
    }

    fn inspect_release_dir(
        &self,
        release_dir: &Path,
        expected_release_id: &str,
    ) -> Result<InstallState, UpdateError> {
        ensure_directory(release_dir)?;
        let manifest_path = release_dir.join("release.json");
        let bytes = read_limited(&manifest_path, MAX_MANIFEST_BYTES)?;
        let verified = verify_release(&bytes, &self.verifying_key, &self.application)?;
        if verified.release_id() != expected_release_id {
            return Err(UpdateError::InvalidState(format!(
                "release ID mismatch: expected {expected_release_id}, found {}",
                verified.release_id()
            )));
        }
        let total_bytes = verify_payload(&release_dir.join("payload"), verified.manifest())?;
        Ok(InstallState {
            application: verified.manifest().application.clone(),
            version: verified.manifest().version.clone(),
            release_id: verified.release_id().to_string(),
            file_count: verified.manifest().files.len(),
            total_bytes,
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CurrentPointer {
    format: String,
    release: String,
}

struct StageReport {
    download: DownloadReport,
    delta_used: bool,
    fallback_reason: Option<String>,
}

impl StageReport {
    fn message(&self) -> String {
        if self.delta_used {
            let mut message = format!(
                "delta verified: {} downloaded payload bytes, {} reused payload bytes",
                self.download.downloaded_bytes, self.download.reused_bytes
            );
            if !self.download.full_fallbacks.is_empty() {
                message.push_str(&format!(
                    "; full download used for {}",
                    self.download.full_fallbacks.join(", ")
                ));
            }
            message
        } else {
            format!(
                "delta unavailable ({}); verified full download of {} payload bytes used",
                self.fallback_reason.as_deref().unwrap_or("unknown error"),
                self.download.downloaded_bytes
            )
        }
    }
}

fn delta_failure(stage: UpdateStage, error: impl ToString) -> StageFailure {
    StageFailure::new(stage, UpdateError::Delta(error.to_string()))
}

struct StageFailure {
    stage: UpdateStage,
    error: UpdateError,
}

impl StageFailure {
    fn new(stage: UpdateStage, error: UpdateError) -> Self {
        Self { stage, error }
    }
}

struct StagingGuard {
    path: PathBuf,
    armed: bool,
}

impl Drop for StagingGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

struct LimitedWriter<W> {
    inner: W,
    hasher: Sha256,
    written: u64,
    limit: u64,
}

impl<W> LimitedWriter<W> {
    fn new(inner: W, limit: u64) -> Self {
        Self {
            inner,
            hasher: Sha256::new(),
            written: 0,
            limit,
        }
    }

    fn into_inner(self) -> W {
        self.inner
    }
}

impl<W: Write> Write for LimitedWriter<W> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let requested = buffer.len() as u64;
        if requested > self.limit.saturating_sub(self.written) {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "response exceeds the signed or configured size",
            ));
        }
        let written = self.inner.write(buffer)?;
        self.hasher.update(&buffer[..written]);
        self.written += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn write_new_file(path: &Path, bytes: &[u8]) -> Result<(), UpdateError> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| io_error("creating file", path, error))?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|error| io_error("writing file", path, error))
}

fn read_limited(path: &Path, limit: u64) -> Result<Vec<u8>, UpdateError> {
    let metadata =
        fs::symlink_metadata(path).map_err(|error| io_error("inspecting file", path, error))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(UpdateError::InvalidState(format!(
            "{} is not a regular file",
            path.display()
        )));
    }
    let file = File::open(path).map_err(|error| io_error("opening file", path, error))?;
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| io_error("reading file", path, error))?;
    if bytes.len() as u64 > limit {
        return Err(UpdateError::InvalidState(format!(
            "{} exceeds the {} byte limit",
            path.display(),
            limit
        )));
    }
    Ok(bytes)
}

fn payload_path(root: &Path, relative: &str) -> PathBuf {
    relative
        .split('/')
        .fold(root.to_path_buf(), |path, segment| path.join(segment))
}

fn verify_payload(root: &Path, manifest: &ReleaseManifest) -> Result<u64, UpdateError> {
    ensure_directory(root)?;
    let mut actual = Vec::new();
    collect_payload_files(root, root, &mut actual)?;
    actual.sort();
    let expected: Vec<String> = manifest
        .files
        .iter()
        .map(|file| file.path.clone())
        .collect();
    if actual != expected {
        if let Some(missing) = expected
            .iter()
            .find(|path| !actual.iter().any(|candidate| candidate == *path))
        {
            return Err(UpdateError::PayloadSet(format!("missing {missing}")));
        }
        if let Some(extra) = actual
            .iter()
            .find(|path| !expected.iter().any(|candidate| candidate == *path))
        {
            return Err(UpdateError::PayloadSet(format!("unexpected {extra}")));
        }
        return Err(UpdateError::PayloadSet(
            "file ordering differs from the canonical manifest".to_string(),
        ));
    }

    let mut total_bytes = 0u64;
    for file in &manifest.files {
        let path = payload_path(root, &file.path);
        let (actual_size, actual_hash) = hash_file(&path)?;
        if actual_size != file.size {
            return Err(UpdateError::SizeMismatch {
                path: file.path.clone(),
                expected: file.size,
                actual: actual_size,
            });
        }
        if actual_hash != file.sha256 {
            return Err(UpdateError::HashMismatch {
                path: file.path.clone(),
                expected: file.sha256.clone(),
                actual: actual_hash,
            });
        }
        total_bytes = total_bytes.checked_add(actual_size).ok_or_else(|| {
            UpdateError::InvalidState("aggregate payload size overflows u64".to_string())
        })?;
    }
    Ok(total_bytes)
}

fn collect_payload_files(
    root: &Path,
    directory: &Path,
    files: &mut Vec<String>,
) -> Result<(), UpdateError> {
    let entries = fs::read_dir(directory)
        .map_err(|error| io_error("reading payload directory", directory, error))?;
    for entry in entries {
        let entry = entry.map_err(|error| io_error("reading payload entry", directory, error))?;
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|error| io_error("inspecting payload entry", &path, error))?;
        if file_type.is_symlink() {
            return Err(UpdateError::InvalidState(format!(
                "payload symlink is not allowed: {}",
                path.display()
            )));
        }
        if file_type.is_dir() {
            collect_payload_files(root, &path, files)?;
        } else if file_type.is_file() {
            let relative = path
                .strip_prefix(root)
                .map_err(|error| UpdateError::InvalidState(error.to_string()))?;
            let mut segments = Vec::new();
            for component in relative.components() {
                match component {
                    Component::Normal(segment) => {
                        let segment = segment.to_str().ok_or_else(|| {
                            UpdateError::InvalidState(format!(
                                "payload path is not UTF-8: {}",
                                path.display()
                            ))
                        })?;
                        segments.push(segment);
                    }
                    _ => {
                        return Err(UpdateError::InvalidState(format!(
                            "payload path is not relative: {}",
                            path.display()
                        )))
                    }
                }
            }
            files.push(segments.join("/"));
        } else {
            return Err(UpdateError::InvalidState(format!(
                "payload entry is not a regular file: {}",
                path.display()
            )));
        }
    }
    Ok(())
}

fn hash_file(path: &Path) -> Result<(u64, String), UpdateError> {
    let mut file = File::open(path).map_err(|error| io_error("opening payload", path, error))?;
    let mut hasher = Sha256::new();
    let mut size = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| io_error("hashing payload", path, error))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        size = size
            .checked_add(read as u64)
            .ok_or_else(|| UpdateError::InvalidState("payload size overflows u64".to_string()))?;
    }
    Ok((size, hex::encode(hasher.finalize())))
}

fn next_operation_id() -> u64 {
    NEXT_OPERATION_ID.fetch_add(1, Ordering::Relaxed)
}
