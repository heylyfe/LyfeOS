use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::error::{io_error, UpdateError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    root: PathBuf,
}

impl Layout {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn data_dir(&self) -> PathBuf {
        self.root.join("data")
    }

    pub(crate) fn releases_dir(&self) -> PathBuf {
        self.root.join("releases")
    }

    pub(crate) fn staging_dir(&self) -> PathBuf {
        self.root.join("staging")
    }

    pub(crate) fn delta_cache_dir(&self) -> PathBuf {
        self.root.join("delta-cache")
    }

    pub(crate) fn current_file(&self) -> PathBuf {
        self.root.join("current.json")
    }

    pub(crate) fn release_dir(&self, release_id: &str) -> PathBuf {
        self.releases_dir().join(release_id)
    }

    pub(crate) fn initialize(&self) -> Result<(), UpdateError> {
        ensure_directory(&self.root)?;
        ensure_directory(&self.releases_dir())?;
        ensure_directory(&self.staging_dir())?;
        ensure_directory(&self.delta_cache_dir())
    }
}

pub(crate) fn ensure_directory(path: &Path) -> Result<(), UpdateError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                return Err(UpdateError::InvalidState(format!(
                    "{} is not a real directory",
                    path.display()
                )));
            }
            return Ok(());
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(io_error("inspecting directory", path, error)),
    }

    fs::create_dir_all(path).map_err(|error| io_error("creating directory", path, error))?;
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| io_error("rechecking directory", path, error))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(UpdateError::InvalidState(format!(
            "{} is not a real directory",
            path.display()
        )));
    }
    Ok(())
}

pub(crate) fn valid_release_id(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}
