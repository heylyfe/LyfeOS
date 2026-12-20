use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;
use std::fs;
use std::path::Path;

use semver::Version;

use crate::layout::valid_release_id;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetentionPolicy {
    keep_versions: usize,
    max_bytes: u64,
}

impl RetentionPolicy {
    pub fn new(keep_versions: usize, max_bytes: u64) -> Self {
        Self {
            keep_versions: keep_versions.clamp(1, 8),
            max_bytes,
        }
    }

    pub fn plan(
        &self,
        active: &str,
        previous: Option<&str>,
        releases: &[ReleaseUsage],
    ) -> Result<RetentionPlan, RetentionError> {
        validate_id(active)?;
        if let Some(previous) = previous {
            validate_id(previous)?;
        }
        let mut identifiers = BTreeSet::new();
        for release in releases {
            validate_id(&release.release_id)?;
            if !identifiers.insert(release.release_id.clone()) {
                return Err(RetentionError::new(format!(
                    "duplicate release {}",
                    release.release_id
                )));
            }
        }
        if !identifiers.contains(active) {
            return Err(RetentionError::new("active release is missing"));
        }
        if previous.is_some_and(|previous| !identifiers.contains(previous)) {
            return Err(RetentionError::new("previous release is missing"));
        }

        let mut protected = BTreeSet::new();
        protected.insert(active.to_string());
        if let Some(previous) = previous {
            protected.insert(previous.to_string());
        }
        let mut ordered: Vec<ReleaseUsage> = releases.to_vec();
        ordered.sort_by(|left, right| {
            right
                .version
                .cmp(&left.version)
                .then_with(|| right.modified_unix.cmp(&left.modified_unix))
                .then_with(|| left.release_id.cmp(&right.release_id))
        });

        let mut keep = Vec::new();
        let mut delete = Vec::new();
        let mut retained_bytes = 0u64;
        for release in ordered {
            let is_protected = protected.contains(&release.release_id);
            let within_count = keep.len() < self.keep_versions;
            let within_cap = retained_bytes.saturating_add(release.total_bytes) <= self.max_bytes;
            if is_protected || (within_count && within_cap) {
                keep.push(release.release_id.clone());
                retained_bytes = retained_bytes.saturating_add(release.total_bytes);
            } else {
                delete.push(release.release_id.clone());
            }
        }
        Ok(RetentionPlan {
            keep,
            delete,
            retained_bytes,
            over_cap_bytes: retained_bytes.saturating_sub(self.max_bytes),
        })
    }

    pub fn apply(
        &self,
        releases_root: &Path,
        active: &str,
        previous: Option<&str>,
        plan: &RetentionPlan,
    ) -> Result<RetentionReport, RetentionError> {
        let metadata = fs::symlink_metadata(releases_root)
            .map_err(|error| RetentionError::new(error.to_string()))?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(RetentionError::new("releases root is not a real directory"));
        }
        let mut protected = BTreeSet::new();
        protected.insert(active.to_string());
        if let Some(previous) = previous {
            protected.insert(previous.to_string());
        }
        let mut paths = Vec::new();
        for release_id in &plan.delete {
            validate_id(release_id)?;
            if protected.contains(release_id) || plan.keep.contains(release_id) {
                return Err(RetentionError::new(format!(
                    "refusing to delete protected release {release_id}"
                )));
            }
            let path = releases_root.join(release_id);
            let metadata = fs::symlink_metadata(&path)
                .map_err(|error| RetentionError::new(error.to_string()))?;
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                return Err(RetentionError::new(format!(
                    "refusing to delete non-directory release {release_id}"
                )));
            }
            paths.push((release_id.clone(), path));
        }
        let mut deleted = Vec::new();
        for (release_id, path) in paths {
            fs::remove_dir_all(&path).map_err(|error| RetentionError::new(error.to_string()))?;
            deleted.push(release_id);
        }
        Ok(RetentionReport {
            deleted,
            retained_bytes: plan.retained_bytes,
            over_cap_bytes: plan.over_cap_bytes,
        })
    }
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        Self {
            keep_versions: 2,
            max_bytes: 4 * 1024 * 1024 * 1024,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseUsage {
    pub release_id: String,
    pub version: Version,
    pub total_bytes: u64,
    pub modified_unix: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetentionPlan {
    pub keep: Vec<String>,
    pub delete: Vec<String>,
    pub retained_bytes: u64,
    pub over_cap_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetentionReport {
    pub deleted: Vec<String>,
    pub retained_bytes: u64,
    pub over_cap_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetentionError {
    message: String,
}

impl RetentionError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for RetentionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for RetentionError {}

fn validate_id(value: &str) -> Result<(), RetentionError> {
    if valid_release_id(value) {
        Ok(())
    } else {
        Err(RetentionError::new("invalid release ID"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(byte: u8) -> String {
        std::iter::repeat_n(byte, 64).map(char::from).collect()
    }

    fn release(byte: u8, major: u64, bytes: u64) -> ReleaseUsage {
        ReleaseUsage {
            release_id: id(byte),
            version: Version::new(major, 0, 0),
            total_bytes: bytes,
            modified_unix: major,
        }
    }

    #[test]
    fn plan_preserves_active_and_previous_even_over_cap() {
        let releases = vec![
            release(b'a', 1, 100),
            release(b'b', 2, 100),
            release(b'c', 3, 100),
            release(b'd', 4, 100),
        ];
        let policy = RetentionPolicy::new(2, 150);
        let plan = policy.plan(&id(b'd'), Some(&id(b'c')), &releases).unwrap();
        assert_eq!(plan.keep, vec![id(b'd'), id(b'c')]);
        assert_eq!(plan.delete, vec![id(b'b'), id(b'a')]);
        assert_eq!(plan.retained_bytes, 200);
        assert_eq!(plan.over_cap_bytes, 50);
    }

    #[test]
    fn apply_deletes_only_unprotected_planned_releases() {
        let temporary = tempfile::tempdir().unwrap();
        let releases = vec![
            release(b'a', 1, 100),
            release(b'b', 2, 100),
            release(b'c', 3, 100),
        ];
        for release in &releases {
            fs::create_dir(temporary.path().join(&release.release_id)).unwrap();
        }
        let policy = RetentionPolicy::default();
        let plan = policy.plan(&id(b'c'), Some(&id(b'b')), &releases).unwrap();
        let report = policy
            .apply(temporary.path(), &id(b'c'), Some(&id(b'b')), &plan)
            .unwrap();
        assert_eq!(report.deleted, vec![id(b'a')]);
        assert!(!temporary.path().join(id(b'a')).exists());
        assert!(temporary.path().join(id(b'b')).exists());
        assert!(temporary.path().join(id(b'c')).exists());

        let forged = RetentionPlan {
            keep: vec![],
            delete: vec![id(b'c')],
            retained_bytes: 0,
            over_cap_bytes: 0,
        };
        assert!(policy
            .apply(temporary.path(), &id(b'c'), Some(&id(b'b')), &forged)
            .is_err());
        assert!(temporary.path().join(id(b'c')).exists());
    }
}
