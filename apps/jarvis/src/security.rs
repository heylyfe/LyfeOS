use std::{
    fs,
    path::{Component, Path, PathBuf},
};

use crate::error::{CoreError, Result};

pub fn resolve_existing_path(path: &Path, roots: &[PathBuf]) -> Result<PathBuf> {
    validate_absolute(path)?;
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        CoreError::InvalidArguments(format!("Cannot inspect {}: {error}", path.display()))
    })?;
    reject_link(&metadata, path)?;
    let canonical = fs::canonicalize(path).map_err(|error| {
        CoreError::InvalidArguments(format!("Cannot resolve {}: {error}", path.display()))
    })?;
    ensure_within_roots(&canonical, roots)?;
    Ok(canonical)
}

pub fn resolve_new_path(path: &Path, roots: &[PathBuf]) -> Result<PathBuf> {
    validate_absolute(path)?;
    let name = path.file_name().ok_or_else(|| {
        CoreError::InvalidArguments("The target must name a new file or folder".to_string())
    })?;
    if fs::symlink_metadata(path).is_ok() {
        return Err(CoreError::InvalidArguments(format!(
            "Target already exists: {}",
            path.display()
        )));
    }
    let parent = path.parent().ok_or_else(|| {
        CoreError::InvalidArguments("The target has no parent directory".to_string())
    })?;
    let parent_metadata = fs::symlink_metadata(parent).map_err(|error| {
        CoreError::InvalidArguments(format!("Cannot inspect parent {}: {error}", parent.display()))
    })?;
    reject_link(&parent_metadata, parent)?;
    if !parent_metadata.is_dir() {
        return Err(CoreError::InvalidArguments(
            "The target parent is not a directory".to_string(),
        ));
    }
    let canonical_parent = fs::canonicalize(parent).map_err(|error| {
        CoreError::InvalidArguments(format!("Cannot resolve parent {}: {error}", parent.display()))
    })?;
    ensure_within_roots(&canonical_parent, roots)?;
    Ok(canonical_parent.join(name))
}

fn validate_absolute(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty() || !path.is_absolute() {
        return Err(CoreError::InvalidArguments(
            "An absolute path is required".to_string(),
        ));
    }
    if path.to_string_lossy().chars().any(char::is_control) {
        return Err(CoreError::InvalidArguments(
            "Paths cannot contain control characters".to_string(),
        ));
    }
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(CoreError::InvalidArguments(
            "Parent-directory components are not accepted".to_string(),
        ));
    }
    Ok(())
}

fn ensure_within_roots(path: &Path, roots: &[PathBuf]) -> Result<()> {
    for root in roots {
        let canonical_root = fs::canonicalize(root).map_err(|error| {
            CoreError::PermissionDenied(format!("Cannot resolve allowed root: {error}"))
        })?;
        if path_within(path, &canonical_root) {
            return Ok(());
        }
    }
    Err(CoreError::PermissionDenied(
        "The path is outside every explicitly allowed root".to_string(),
    ))
}

fn path_within(path: &Path, root: &Path) -> bool {
    let path_components = path.components().collect::<Vec<_>>();
    let root_components = root.components().collect::<Vec<_>>();
    if path_components.len() < root_components.len() {
        return false;
    }
    path_components
        .iter()
        .zip(root_components.iter())
        .all(|(left, right)| component_eq(left, right))
}

fn component_eq(left: &Component<'_>, right: &Component<'_>) -> bool {
    #[cfg(windows)]
    {
        left.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&right.as_os_str().to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        left == right
    }
}

fn reject_link(metadata: &fs::Metadata, path: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err(CoreError::PermissionDenied(format!(
                "Reparse points are not allowed: {}",
                path.display()
            )));
        }
    }
    if metadata.file_type().is_symlink() {
        return Err(CoreError::PermissionDenied(format!(
            "Symbolic links are not allowed: {}",
            path.display()
        )));
    }
    Ok(())
}
