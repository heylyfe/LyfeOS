use crate::model::{ReleaseRef, RetainedRelease};
use crate::sources::{ReleaseStore, SourceError};
use ed25519_dalek::VerifyingKey;
use semver::Version;
use std::fs;
use std::io::Read;
use updater_core::{verify_release, Layout, NoopReporter, Updater, MAX_MANIFEST_BYTES};

/// Recovery view of one app's Updater installation (apps/updater).
///
/// The active release comes from `Updater::inspect`, which verifies the
/// signature, release ID and every payload file. Retained releases are
/// listed from the documented `<root>/releases/<id>/release.json` layout and
/// checked with `verify_release`. Activation goes through
/// `Updater::rollback_to`, which verifies before and after switching.
pub struct UpdaterReleases {
    updater: Updater,
    layout: Layout,
    verifying_key: VerifyingKey,
    application: String,
}

impl UpdaterReleases {
    /// `updater` must have been built from the same layout, key and
    /// application name.
    pub fn new(
        updater: Updater,
        layout: Layout,
        verifying_key: VerifyingKey,
        application: impl Into<String>,
    ) -> Self {
        Self {
            updater,
            layout,
            verifying_key,
            application: application.into(),
        }
    }

    fn read_envelope(&self, release_id: &str) -> Result<Vec<u8>, String> {
        let path = self
            .layout
            .root()
            .join("releases")
            .join(release_id)
            .join("release.json");
        let metadata =
            fs::symlink_metadata(&path).map_err(|error| format!("release.json: {error}"))?;
        if !metadata.is_file() {
            return Err("release.json is not a regular file".to_owned());
        }
        let file = fs::File::open(&path).map_err(|error| format!("release.json: {error}"))?;
        let mut bytes = Vec::new();
        file.take(MAX_MANIFEST_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("release.json: {error}"))?;
        if bytes.len() as u64 > MAX_MANIFEST_BYTES {
            return Err("release.json is too large".to_owned());
        }
        Ok(bytes)
    }
}

fn valid_release_id(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

impl ReleaseStore for UpdaterReleases {
    fn application(&self) -> &str {
        &self.application
    }

    fn active(&mut self) -> Result<ReleaseRef, SourceError> {
        self.updater
            .inspect()
            .map(|state| ReleaseRef {
                release_id: state.release_id,
                version: state.version.to_string(),
            })
            .map_err(|error| SourceError::new(error.to_string()))
    }

    fn retained(&mut self) -> Result<Vec<RetainedRelease>, SourceError> {
        let directory = self.layout.root().join("releases");
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => {
                return Err(SourceError::new(format!(
                    "listing {}: {error}",
                    directory.display()
                )))
            }
        };
        let mut releases: Vec<(Option<Version>, RetainedRelease)> = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| SourceError::new(error.to_string()))?;
            let Some(release_id) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if !valid_release_id(&release_id) {
                continue;
            }
            let checked = self.read_envelope(&release_id).and_then(|bytes| {
                verify_release(&bytes, &self.verifying_key, &self.application)
                    .map_err(|error| error.to_string())
                    .and_then(|verified| {
                        if verified.release_id() == release_id {
                            Ok(verified.manifest().version.clone())
                        } else {
                            Err("signed manifest does not match its directory name".to_owned())
                        }
                    })
            });
            match checked {
                Ok(version) => releases.push((
                    Some(version.clone()),
                    RetainedRelease {
                        release_id,
                        version: Some(version.to_string()),
                        problem: None,
                    },
                )),
                Err(problem) => releases.push((
                    None,
                    RetainedRelease {
                        release_id,
                        version: None,
                        problem: Some(problem),
                    },
                )),
            }
        }
        releases.sort_by(|left, right| {
            left.0
                .cmp(&right.0)
                .then_with(|| left.1.release_id.cmp(&right.1.release_id))
        });
        Ok(releases.into_iter().map(|(_, release)| release).collect())
    }

    fn activate(&mut self, release_id: &str) -> Result<(), SourceError> {
        // The returned state is ignored on purpose: Recovery re-reads.
        self.updater
            .rollback_to(release_id, &mut NoopReporter)
            .map(|_| ())
            .map_err(|error| SourceError::new(error.to_string()))
    }
}
