//! Extraction destination validation and symlink-safe output creation.
//!
//! Guarantees provided here:
//! * the destination itself must not be a symlink and must be a directory;
//! * no existing path component inside the destination may be a symlink;
//! * after creating parent directories, the canonical parent must still be
//!   inside the canonical destination;
//! * existing output files are never written through a symlink, and files are
//!   created with `create_new` so an existing file is never truncated by
//!   accident;
//! * on Unix, created files get mode 0644 and directories 0755 regardless of
//!   archived permissions, so extracted files are never executable.

use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::control::{ExtractionControl, OverwriteDecision};
use crate::error::ArchiveError;
use crate::options::OverwriteBehavior;

pub(crate) struct Destination {
    root: PathBuf,
    root_canonical: PathBuf,
}

pub(crate) struct OutputFile {
    pub file: fs::File,
    pub temporary: Option<PathBuf>,
    pub destination: PathBuf,
}

pub(crate) enum ExistingFile {
    Write(OutputFile),
    Skip,
}

static NEXT_TEMP_FILE: AtomicU64 = AtomicU64::new(0);

impl Destination {
    /// Validates (and creates if missing) the extraction destination.
    pub(crate) fn new(path: &Path) -> Result<Self, ArchiveError> {
        match fs::symlink_metadata(path) {
            Ok(md) => {
                if md.file_type().is_symlink() {
                    return Err(ArchiveError::DestinationSymlink(path.to_path_buf()));
                }
                if !md.is_dir() {
                    return Err(ArchiveError::DestinationNotDirectory(path.to_path_buf()));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                fs::create_dir_all(path)?;
            }
            Err(e) => return Err(ArchiveError::Io(e)),
        }
        // After creation, refuse a destination that resolved through a symlink.
        let meta = fs::symlink_metadata(path)?;
        if meta.file_type().is_symlink() {
            return Err(ArchiveError::DestinationSymlink(path.to_path_buf()));
        }
        let root_canonical = fs::canonicalize(path)?;
        Ok(Destination {
            root: path.to_path_buf(),
            root_canonical,
        })
    }

    /// Creates the parent directories for `rel` component by component,
    /// refusing to descend through any symlink, and returns the directory the
    /// output file should be created in.
    pub(crate) fn prepare_parent(&self, rel: &Path, entry: &str) -> Result<PathBuf, ArchiveError> {
        let mut current = self.root.clone();
        if let Some(parent) = rel.parent() {
            for comp in parent.components() {
                match comp {
                    Component::Normal(part) => current.push(part),
                    // validate_entry_name already removed these; stay defensive.
                    _ => {
                        return Err(ArchiveError::EscapesDestination {
                            entry: entry.to_string(),
                        })
                    }
                }
                match fs::symlink_metadata(&current) {
                    Ok(md) => {
                        if md.file_type().is_symlink() || !md.is_dir() {
                            return Err(ArchiveError::EscapesDestination {
                                entry: entry.to_string(),
                            });
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        fs::create_dir(&current)?;
                        set_dir_permissions(&current)?;
                    }
                    Err(e) => return Err(ArchiveError::Io(e)),
                }
            }
        }
        // Final containment check on the canonical path.
        let canonical = fs::canonicalize(&current)?;
        if !canonical.starts_with(&self.root_canonical) {
            return Err(ArchiveError::EscapesDestination {
                entry: entry.to_string(),
            });
        }
        Ok(current)
    }

    /// Creates a directory entry (and its parents) safely.
    pub(crate) fn create_directory(&self, rel: &Path, entry: &str) -> Result<(), ArchiveError> {
        self.prepare_parent(rel, entry)?;
        let dir = self.root.join(rel);
        match fs::symlink_metadata(&dir) {
            Ok(md) => {
                if md.file_type().is_symlink() || !md.is_dir() {
                    return Err(ArchiveError::EscapesDestination {
                        entry: entry.to_string(),
                    });
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                fs::create_dir(&dir)?;
                set_dir_permissions(&dir)?;
            }
            Err(e) => return Err(ArchiveError::Io(e)),
        }
        Ok(())
    }

    /// Opens the output file for `rel` according to the overwrite policy.
    /// The returned file is always newly created (`create_new`). Confirmed
    /// replacements use a sibling temporary file and leave the original in
    /// place until [`Destination::commit_replace`].
    pub(crate) fn open_output(
        &self,
        rel: &Path,
        entry: &str,
        overwrite: OverwriteBehavior,
        control: &mut dyn ExtractionControl,
    ) -> Result<ExistingFile, ArchiveError> {
        let parent = self.prepare_parent(rel, entry)?;
        let file_name = rel.file_name().ok_or_else(|| ArchiveError::EscapesDestination {
            entry: entry.to_string(),
        })?;
        let out = parent.join(file_name);

        match fs::symlink_metadata(&out) {
            Ok(md) => {
                if md.file_type().is_symlink() {
                    return Err(ArchiveError::UnsafeOverwrite(out));
                }
                match overwrite {
                    OverwriteBehavior::Error => Err(ArchiveError::AlreadyExists(out)),
                    OverwriteBehavior::Skip => Ok(ExistingFile::Skip),
                    OverwriteBehavior::Replace => {
                        if !md.is_file() {
                            return Err(ArchiveError::UnsafeOverwrite(out));
                        }
                        match control.confirm_overwrite(&out)? {
                            OverwriteDecision::Skip => Ok(ExistingFile::Skip),
                            OverwriteDecision::Replace => {
                                let (file, temporary) = create_replacement_file(&out)?;
                                Ok(ExistingFile::Write(OutputFile {
                                    file,
                                    temporary: Some(temporary),
                                    destination: out,
                                }))
                            }
                        }
                    }
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(ExistingFile::Write(OutputFile {
                file: create_file(&out)?,
                temporary: None,
                destination: out,
            })),
            Err(e) => Err(ArchiveError::Io(e)),
        }
    }

    pub(crate) fn commit_replace(
        &self,
        temporary: &Path,
        destination: &Path,
    ) -> Result<(), ArchiveError> {
        let parent = destination
            .parent()
            .ok_or_else(|| ArchiveError::EscapesDestination {
                entry: destination.display().to_string(),
            })?;
        if !fs::canonicalize(parent)?.starts_with(&self.root_canonical) {
            return Err(ArchiveError::EscapesDestination {
                entry: destination.display().to_string(),
            });
        }
        let metadata = fs::symlink_metadata(destination)?;
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(ArchiveError::UnsafeOverwrite(destination.to_path_buf()));
        }
        fs::rename(temporary, destination)?;
        Ok(())
    }

    pub(crate) fn cleanup_output(&self, path: &Path) {
        if let Ok(md) = fs::symlink_metadata(path) {
            if md.is_file() && !md.file_type().is_symlink() {
                let _ = fs::remove_file(path);
            }
        }
    }
}

fn create_file(path: &Path) -> Result<fs::File, ArchiveError> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // Never preserve archived permission bits: extracted files must not
        // be executable.
        opts.mode(0o644);
    }
    Ok(opts.open(path)?)
}

fn create_replacement_file(destination: &Path) -> Result<(fs::File, PathBuf), ArchiveError> {
    let name = destination
        .file_name()
        .ok_or_else(|| ArchiveError::EscapesDestination {
            entry: destination.display().to_string(),
        })?
        .to_string_lossy();
    for _ in 0..100 {
        let id = NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed);
        let temporary =
            destination.with_file_name(format!(".{name}.lyfeos-{}-{id}.tmp", std::process::id()));
        match create_file(&temporary) {
            Ok(file) => return Ok((file, temporary)),
            Err(ArchiveError::Io(error)) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(ArchiveError::Io(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not allocate a temporary replacement file",
    )))
}

#[cfg(unix)]
fn set_dir_permissions(path: &Path) -> Result<(), ArchiveError> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    Ok(())
}

#[cfg(not(unix))]
fn set_dir_permissions(_path: &Path) -> Result<(), ArchiveError> {
    Ok(())
}
