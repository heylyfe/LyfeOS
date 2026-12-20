use ed25519_dalek::VerifyingKey;
use std::path::Path;
use updater_core::{verify_release, Layout, Updater};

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
}
