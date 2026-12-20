use crate::{
    Action, ActionError, ActionOutput, ActionPolicy, ActionPreview, Permission, UndoOperation,
    UndoReceipt,
};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::process::{Command, Stdio};

pub const COPY_ACTION_KIND: &str = "builtin.file.copy";
pub const MOVE_ACTION_KIND: &str = "builtin.file.move";
pub const OPEN_ACTION_KIND: &str = "builtin.file.open";
pub const BUILTIN_ACTION_KINDS: [&str; 3] = [COPY_ACTION_KIND, MOVE_ACTION_KIND, OPEN_ACTION_KIND];

const COPY_CAPABILITY: &str = "file.copy";
const MOVE_CAPABILITY: &str = "file.move";
const OPEN_CAPABILITY: &str = "file.open";

#[derive(Clone, Copy, Debug, Default)]
pub struct BuiltinPolicy;

impl ActionPolicy for BuiltinPolicy {
    fn required_permission(&self, action: &Action) -> Result<Permission, ActionError> {
        match action.kind.as_str() {
            COPY_ACTION_KIND => Ok(file_paths(action, COPY_CAPABILITY)?.permission),
            MOVE_ACTION_KIND => Ok(file_paths(action, MOVE_CAPABILITY)?.permission),
            OPEN_ACTION_KIND => Ok(open_paths(action)?.permission),
            kind => Err(ActionError::new(format!(
                "Unknown built-in action kind: {kind}"
            ))),
        }
    }

    fn describe(&self, action: &Action) -> Result<ActionPreview, ActionError> {
        match action.kind.as_str() {
            COPY_ACTION_KIND => {
                let paths = file_paths(action, COPY_CAPABILITY)?;
                Ok(ActionPreview {
                    summary: format!(
                        "Copy {} to {}; the source is unchanged and an existing destination is never overwritten.",
                        paths.source.display(),
                        paths.destination.display()
                    ),
                    undo_notes: format!(
                        "Undo: delete only the newly created {} after verifying its identity and contents. If the worker was killed during copying, inspect for a partial destination before deleting it.",
                        paths.destination.display()
                    ),
                })
            }
            MOVE_ACTION_KIND => {
                let paths = file_paths(action, MOVE_CAPABILITY)?;
                Ok(ActionPreview {
                    summary: format!(
                        "Move {} to {} using a same-filesystem hard link and unlink; an existing destination is never overwritten.",
                        paths.source.display(),
                        paths.destination.display()
                    ),
                    undo_notes: format!(
                        "Undo: if {} is the moved file and {} is absent, move it back to {}. If both names exist after interruption, verify their identity before removing either. Cross-filesystem moves are rejected.",
                        paths.destination.display(),
                        paths.source.display(),
                        paths.source.display()
                    ),
                })
            }
            OPEN_ACTION_KIND => {
                let paths = open_paths(action)?;
                Ok(ActionPreview {
                    summary: format!(
                        "Open {} with the default application; the core does not edit the file.",
                        paths.source.display()
                    ),
                    undo_notes: "Undo: there is no reliable automatic undo. Close the opened application and manually reverse any application-side changes. Open only trusted files; macros and application add-ins may have external effects.".to_owned(),
                })
            }
            kind => Err(ActionError::new(format!(
                "Unknown built-in action kind: {kind}"
            ))),
        }
    }
}

struct FilePaths {
    source: PathBuf,
    destination: PathBuf,
    permission: Permission,
}

struct OpenPaths {
    source: PathBuf,
    permission: Permission,
}

fn file_paths(action: &Action, capability: &str) -> Result<FilePaths, ActionError> {
    expect_keys(action, &["source", "folder"])?;
    let source = canonical_file(required_text(action, "source")?)?;
    let folder = canonical_folder(required_text(action, "folder")?)?;
    let file_name = source
        .file_name()
        .ok_or_else(|| ActionError::new("The source file has no file name"))?;
    let destination = folder.join(file_name);
    ensure_destination_absent(&destination)?;
    if source == destination {
        return Err(ActionError::new("Source and destination are the same file"));
    }
    let permission = path_permission(capability, &[source.clone(), destination.clone()])?;
    Ok(FilePaths {
        source,
        destination,
        permission,
    })
}

fn open_paths(action: &Action) -> Result<OpenPaths, ActionError> {
    expect_keys(action, &["path"])?;
    let source = canonical_file(required_text(action, "path")?)?;
    let permission = path_permission(OPEN_CAPABILITY, std::slice::from_ref(&source))?;
    Ok(OpenPaths { source, permission })
}

fn expect_keys(action: &Action, keys: &[&str]) -> Result<(), ActionError> {
    if action.input.len() != keys.len() || keys.iter().any(|key| !action.input.contains_key(*key)) {
        return Err(ActionError::new(format!(
            "Action {} requires exactly these inputs: {}",
            action.id,
            keys.join(", ")
        )));
    }
    Ok(())
}

fn required_text<'a>(action: &'a Action, key: &str) -> Result<&'a str, ActionError> {
    match action.input.get(key) {
        Some(crate::Value::Text(value)) if !value.trim().is_empty() => Ok(value),
        _ => Err(ActionError::new(format!(
            "Action {} requires a non-empty text input named {key}",
            action.id
        ))),
    }
}

fn canonical_file(input: &str) -> Result<PathBuf, ActionError> {
    let path = Path::new(input);
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        ActionError::new(format!(
            "Could not inspect source {}: {error}",
            path.display()
        ))
    })?;
    if metadata.file_type().is_symlink() {
        return Err(ActionError::new(format!(
            "Symbolic-link sources are rejected: {}",
            path.display()
        )));
    }
    if !metadata.is_file() {
        return Err(ActionError::new(format!(
            "Source is not a regular file: {}",
            path.display()
        )));
    }
    let canonical = fs::canonicalize(path)?;
    path_text(&canonical)?;
    Ok(canonical)
}

fn canonical_folder(input: &str) -> Result<PathBuf, ActionError> {
    let path = Path::new(input);
    let canonical = fs::canonicalize(path).map_err(|error| {
        ActionError::new(format!(
            "Could not resolve destination folder {}: {error}",
            path.display()
        ))
    })?;
    if !fs::metadata(&canonical)?.is_dir() {
        return Err(ActionError::new(format!(
            "Destination is not a folder: {}",
            canonical.display()
        )));
    }
    path_text(&canonical)?;
    Ok(canonical)
}

fn ensure_destination_absent(destination: &Path) -> Result<(), ActionError> {
    match fs::symlink_metadata(destination) {
        Ok(_) => Err(ActionError::new(format!(
            "Destination already exists and will not be overwritten: {}",
            destination.display()
        ))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(ActionError::new(format!(
            "Could not inspect destination {}: {error}",
            destination.display()
        ))),
    }
}

fn path_text(path: &Path) -> Result<String, ActionError> {
    path.to_str().map(str::to_owned).ok_or_else(|| {
        ActionError::new(format!("Non-UTF-8 paths are rejected: {}", path.display()))
    })
}

fn path_permission(capability: &str, paths: &[PathBuf]) -> Result<Permission, ActionError> {
    let resources = paths
        .iter()
        .map(|path| path_text(path))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Permission::new(
        capability,
        serde_json::to_string(&resources)?,
    ))
}

fn verify_permission(action: &Action, required: &Permission) -> Result<(), ActionError> {
    if &action.permission != required {
        return Err(ActionError::new(format!(
            "Worker permission mismatch for {}: requested {}:{}, required {}:{}",
            action.id,
            action.permission.capability,
            action.permission.resource,
            required.capability,
            required.resource
        )));
    }
    Ok(())
}

pub(crate) fn execute_builtin(action: &Action) -> Result<ActionOutput, ActionError> {
    match action.kind.as_str() {
        COPY_ACTION_KIND => {
            let paths = file_paths(action, COPY_CAPABILITY)?;
            verify_permission(action, &paths.permission)?;
            copy_file(action, &paths)
        }
        MOVE_ACTION_KIND => {
            let paths = file_paths(action, MOVE_CAPABILITY)?;
            verify_permission(action, &paths.permission)?;
            move_file(action, &paths)
        }
        OPEN_ACTION_KIND => {
            let paths = open_paths(action)?;
            verify_permission(action, &paths.permission)?;
            open_file(action, &paths)
        }
        kind => Err(ActionError::new(format!(
            "Unknown built-in action kind: {kind}"
        ))),
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UndoVerification {
    pub message: String,
}

pub fn verify_undo(receipt: &UndoReceipt) -> Result<UndoVerification, ActionError> {
    let source = Path::new(&receipt.source);
    let destination = Path::new(&receipt.destination);
    match receipt.operation {
        UndoOperation::Copy => {
            verify_file_identity(source, &receipt.source_sha256, "source")?;
            verify_file_identity(destination, &receipt.destination_sha256, "destination")?;
            Ok(UndoVerification {
                message: format!(
                    "Copy identities verified. After a new explicit approval, manual undo may delete only {}; no file was changed by verification.",
                    destination.display()
                ),
            })
        }
        UndoOperation::Move => {
            verify_file_identity(destination, &receipt.destination_sha256, "destination")?;
            ensure_absolute(source)?;
            match fs::symlink_metadata(source) {
                Ok(_) => {
                    return Err(ActionError::new(format!(
                        "Undo stopped: original source {} already exists. No files changed.",
                        source.display()
                    )));
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(ActionError::new(format!(
                        "Undo stopped: could not inspect original source {}: {error}",
                        source.display()
                    )));
                }
            }
            Ok(UndoVerification {
                message: format!(
                    "Move identity verified and original source is absent. After a new explicit approval, manual undo may move {} back to {}; no file was changed by verification.",
                    destination.display(),
                    source.display()
                ),
            })
        }
    }
}

fn verify_file_identity(path: &Path, expected: &str, label: &str) -> Result<(), ActionError> {
    ensure_absolute(path)?;
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        ActionError::new(format!(
            "Undo stopped: could not inspect {label} {}: {error}. No files changed.",
            path.display()
        ))
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(ActionError::new(format!(
            "Undo stopped: {label} {} is not a regular non-symlink file. No files changed.",
            path.display()
        )));
    }
    let actual = file_sha256(path)?;
    if actual != expected {
        return Err(ActionError::new(format!(
            "Undo stopped: {label} identity mismatch for {}. No files changed.",
            path.display()
        )));
    }
    Ok(())
}

fn ensure_absolute(path: &Path) -> Result<(), ActionError> {
    if path.is_absolute() {
        Ok(())
    } else {
        Err(ActionError::new(format!(
            "Undo stopped: receipt path {} is not absolute. No files changed.",
            path.display()
        )))
    }
}

fn file_sha256(path: &Path) -> Result<String, ActionError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    let mut output = String::with_capacity(64);
    for byte in hasher.finalize() {
        output.push_str(&format!("{byte:02x}"));
    }
    Ok(output)
}

fn undo_receipt(
    action: &Action,
    operation: UndoOperation,
    paths: &FilePaths,
    source_sha256: String,
    destination_sha256: String,
) -> UndoReceipt {
    let instructions = match operation {
        UndoOperation::Copy => format!(
            "Call verify_undo and review both paths. After a new explicit approval, delete only {} if both identities still match; verification does not delete anything.",
            paths.destination.display()
        ),
        UndoOperation::Move => format!(
            "Call verify_undo and review both paths. After a new explicit approval, move {} back to {} only if the destination identity matches and the source is absent; verification does not move anything.",
            paths.destination.display(),
            paths.source.display()
        ),
    };
    UndoReceipt {
        action_id: action.id.clone(),
        operation,
        source: paths.source.to_string_lossy().into_owned(),
        destination: paths.destination.to_string_lossy().into_owned(),
        source_sha256,
        destination_sha256,
        instructions,
    }
}

struct RemoveFileOnDrop {
    path: PathBuf,
    armed: bool,
}

impl RemoveFileOnDrop {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for RemoveFileOnDrop {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn copy_file(action: &Action, paths: &FilePaths) -> Result<ActionOutput, ActionError> {
    let mut source = File::open(&paths.source)?;
    let mut destination = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&paths.destination)?;
    let mut guard = RemoveFileOnDrop::new(paths.destination.clone());
    io::copy(&mut source, &mut destination)?;
    destination.sync_all()?;
    let source_sha256 = file_sha256(&paths.source)?;
    let destination_sha256 = file_sha256(&paths.destination)?;
    if source_sha256 != destination_sha256 {
        return Err(ActionError::new(
            "Copy source and destination hashes differ; the new destination was removed",
        ));
    }
    let receipt = undo_receipt(
        action,
        UndoOperation::Copy,
        paths,
        source_sha256,
        destination_sha256,
    );
    guard.disarm();
    Ok(ActionOutput::new(format!(
        "Action {} copied {} to {}",
        action.id,
        paths.source.display(),
        paths.destination.display()
    ))
    .with_undo(receipt))
}

fn move_file(action: &Action, paths: &FilePaths) -> Result<ActionOutput, ActionError> {
    let source_sha256 = file_sha256(&paths.source).map_err(|error| {
        ActionError::new(format!(
            "Move not started because source hashing failed: {error}"
        ))
    })?;
    fs::hard_link(&paths.source, &paths.destination).map_err(|error| {
        ActionError::new(format!(
            "Move requires a same-filesystem hard-link support and an absent destination: {error}"
        ))
    })?;
    if let Err(error) = fs::remove_file(&paths.source) {
        return Err(ActionError::new(format!(
            "Move created {} but could not remove {}: {error}. Both names remain; verify their identity before cleanup.",
            paths.destination.display(),
            paths.source.display()
        )));
    }
    let destination_sha256 = file_sha256(&paths.destination).map_err(|error| {
        ActionError::new(format!(
            "Move completed but receipt hashing failed: {error}. Verify {} manually before any undo.",
            paths.destination.display()
        ))
    })?;
    if source_sha256 != destination_sha256 {
        return Err(ActionError::new(format!(
            "Move completed but content changed during the operation. Verify {} manually before any undo.",
            paths.destination.display()
        )));
    }
    let receipt = undo_receipt(
        action,
        UndoOperation::Move,
        paths,
        source_sha256,
        destination_sha256,
    );
    Ok(ActionOutput::new(format!(
        "Action {} moved {} to {}",
        action.id,
        paths.source.display(),
        paths.destination.display()
    ))
    .with_undo(receipt))
}

#[cfg(windows)]
fn open_file(action: &Action, paths: &OpenPaths) -> Result<ActionOutput, ActionError> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let path: Vec<u16> = paths
        .source
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            std::ptr::null(),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (result as isize) <= 32 {
        return Err(ActionError::new(format!(
            "ShellExecuteW could not open {}: {}",
            paths.source.display(),
            std::io::Error::last_os_error()
        )));
    }
    Ok(ActionOutput::new(format!(
        "Action {} requested the default application for {}",
        action.id,
        paths.source.display()
    )))
}

#[cfg(target_os = "linux")]
fn open_file(action: &Action, paths: &OpenPaths) -> Result<ActionOutput, ActionError> {
    let status = Command::new("xdg-open")
        .arg(&paths.source)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if !status.success() {
        return Err(ActionError::new(format!(
            "xdg-open failed for {} with {status}",
            paths.source.display()
        )));
    }
    Ok(ActionOutput::new(format!(
        "Action {} requested the default application for {}",
        action.id,
        paths.source.display()
    )))
}

#[cfg(not(any(windows, target_os = "linux")))]
fn open_file(_action: &Action, _paths: &OpenPaths) -> Result<ActionOutput, ActionError> {
    Err(ActionError::new(
        "Opening files is supported only on Windows and Linux",
    ))
}
