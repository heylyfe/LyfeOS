use ed25519_dalek::VerifyingKey;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use updater_core::{
    verify_release, DownloadError, Layout, NoopReporter, ReleaseSource, UpdateStage, UpdateStatus,
    Updater,
};

/// Never fetched over the network: names the pack's `release.json` for the
/// Updater, which only accepts HTTPS URLs.
const PACK_MANIFEST_URL: &str = "https://pack.invalid/release.json";

/// What Setup needs from a verified, signed release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub release_id: String,
    pub version: String,
    pub files: Vec<ReleaseFileInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseFileInfo {
    /// `/`-separated path inside the payload, already checked by the Updater
    /// (no absolute paths, traversal, device names or streams).
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

/// Setup's view of the Updater. Setup never checks signatures itself.
pub trait Releases {
    /// Verifies a signed `app-release-v1` envelope for `application`.
    fn verify(&self, envelope: &[u8], application: &str) -> Result<ReleaseInfo, String>;
    /// Re-verifies an installed app root (signature, file set, sizes, hashes)
    /// and returns the active version.
    fn inspect(&self, app_root: &Path, application: &str) -> Result<String, String>;
    /// Updates an installed app root from a pack folder (`<pack>/<id>`,
    /// holding `release.json` and `payload/`) and returns the active version.
    fn update(&self, app_root: &Path, application: &str, from: &Path) -> Result<String, String> {
        let _ = (app_root, application, from);
        Err("updating is not supported here".to_owned())
    }
    /// The older version still kept beside the active one, if any.
    fn previous(&self, app_root: &Path, application: &str) -> Option<String> {
        let _ = (app_root, application);
        None
    }
    /// Switches back to [`Releases::previous`] and returns that version.
    fn go_back(&self, app_root: &Path, application: &str) -> Result<String, String> {
        let _ = (app_root, application);
        Err("going back is not supported here".to_owned())
    }
}

/// Adapter over `apps/updater`'s public API.
pub struct UpdaterReleases {
    key: VerifyingKey,
}

impl UpdaterReleases {
    /// `key` is the pinned release-signing key shipped inside Setup.
    pub fn new(key: VerifyingKey) -> Self {
        Self { key }
    }

    /// The release key this program was built with (docs/setup/PACK.md).
    pub fn built_in() -> Result<Self, String> {
        let key = option_env!("LYFEOS_RELEASE_KEY")
            .ok_or("this program was built without the release key (see docs/setup/PACK.md)")?;
        let key: [u8; 32] = hex::decode(key)
            .ok()
            .and_then(|k| k.try_into().ok())
            .ok_or("LYFEOS_RELEASE_KEY must be 64 hex digits")?;
        VerifyingKey::from_bytes(&key)
            .map(Self::new)
            .map_err(|e| e.to_string())
    }
}

impl Releases for UpdaterReleases {
    fn verify(&self, envelope: &[u8], application: &str) -> Result<ReleaseInfo, String> {
        let verified =
            verify_release(envelope, &self.key, application).map_err(|e| e.to_string())?;
        Ok(ReleaseInfo {
            release_id: verified.release_id().to_owned(),
            version: verified.manifest().version.to_string(),
            files: verified
                .manifest()
                .files
                .iter()
                .map(|f| ReleaseFileInfo {
                    path: f.path.clone(),
                    size: f.size,
                    sha256: f.sha256.clone(),
                })
                .collect(),
        })
    }

    fn inspect(&self, app_root: &Path, application: &str) -> Result<String, String> {
        Updater::new(Layout::new(app_root), self.key, application)
            .inspect()
            .map(|state| state.version.to_string())
            .map_err(|e| e.to_string())
    }

    fn update(&self, app_root: &Path, application: &str, from: &Path) -> Result<String, String> {
        let envelope = std::fs::read(from.join("release.json")).map_err(|e| e.to_string())?;
        let verified =
            verify_release(&envelope, &self.key, application).map_err(|e| e.to_string())?;
        let mut source = PackSource {
            envelope,
            files: verified
                .manifest()
                .files
                .iter()
                .map(|f| {
                    let path = f
                        .path
                        .split('/')
                        .fold(from.join("payload"), |p, s| p.join(s));
                    (f.url.clone(), path)
                })
                .collect(),
        };
        let report = Updater::new(Layout::new(app_root), self.key, application).update(
            &mut source,
            PACK_MANIFEST_URL,
            &mut NoopReporter,
        );
        // Unchanged with a stage other than Complete means a failed attempt.
        match (report.status, report.stage, report.active) {
            (UpdateStatus::Updated, _, Some(a))
            | (UpdateStatus::Unchanged, UpdateStage::Complete, Some(a)) => {
                Ok(a.version.to_string())
            }
            _ => Err(report.message),
        }
    }

    fn previous(&self, app_root: &Path, application: &str) -> Option<String> {
        let updater = Updater::new(Layout::new(app_root), self.key, application);
        Some(updater.previous().ok()??.1.to_string())
    }

    fn go_back(&self, app_root: &Path, application: &str) -> Result<String, String> {
        let updater = Updater::new(Layout::new(app_root), self.key, application);
        let (id, _) = updater
            .previous()
            .map_err(|e| e.to_string())?
            .ok_or("there is no older version to go back to")?;
        updater
            .rollback_to(&id, &mut NoopReporter)
            .map(|state| state.version.to_string())
            .map_err(|e| e.to_string())
    }
}

/// Serves a pack folder to the Updater: the manifest, then each file by the
/// URL its signed manifest lists. The Updater re-checks every byte.
struct PackSource {
    envelope: Vec<u8>,
    files: HashMap<String, PathBuf>,
}

impl ReleaseSource for PackSource {
    fn fetch(&mut self, url: &str, output: &mut dyn Write) -> Result<(), DownloadError> {
        let io = |e: std::io::Error| DownloadError::new(e.to_string());
        if url == PACK_MANIFEST_URL {
            return output.write_all(&self.envelope).map_err(io);
        }
        let path = self
            .files
            .get(url)
            .ok_or_else(|| DownloadError::new(format!("{url} is not in this pack")))?;
        std::io::copy(&mut std::fs::File::open(path).map_err(io)?, output).map_err(io)?;
        Ok(())
    }
}
