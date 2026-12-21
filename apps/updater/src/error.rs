use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{message}")]
pub struct DownloadError {
    message: String,
}

impl DownloadError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl From<io::Error> for DownloadError {
    fn from(error: io::Error) -> Self {
        Self::new(error.to_string())
    }
}

#[derive(Debug, Error)]
pub enum UpdateError {
    #[error("I/O error while {action} at {path}: {source}")]
    Io {
        action: &'static str,
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("release download failed: {message}")]
    Download { message: String },
    #[error("delta update failed: {0}")]
    Delta(String),
    #[error("invalid release URL: {0}")]
    InvalidUrl(String),
    #[error("invalid release manifest: {0}")]
    InvalidManifest(String),
    #[error("release signature verification failed")]
    InvalidSignature,
    #[error("invalid install state: {0}")]
    InvalidState(String),
    #[error("payload size mismatch for {path}: expected {expected}, found {actual}")]
    SizeMismatch {
        path: String,
        expected: u64,
        actual: u64,
    },
    #[error("payload hash mismatch for {path}: expected {expected}, found {actual}")]
    HashMismatch {
        path: String,
        expected: String,
        actual: String,
    },
    #[error("payload set differs from the manifest: {0}")]
    PayloadSet(String),
    #[error("post-update health check failed: {0}")]
    HealthCheck(String),
    #[error("release-note consent failed: {0}")]
    Consent(String),
    #[error("retention failed: {0}")]
    Retention(String),
    #[error("atomic swap failed: {0}")]
    Swap(#[source] io::Error),
}

pub(crate) fn io_error(action: &'static str, path: &Path, source: io::Error) -> UpdateError {
    UpdateError::Io {
        action,
        path: path.to_path_buf(),
        source,
    }
}
