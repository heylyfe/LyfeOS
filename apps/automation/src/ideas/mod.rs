use std::fmt;

use crate::model::{Action, ActionPreview, IdeaUndoReceipt, Permission, Value};
use crate::worker::{ActionError, ActionPolicy};

mod alerts;
mod backup;
mod day_summary;
mod gaming;
mod jarvis_frontend;
mod project;

pub use alerts::*;
pub use backup::*;
pub use day_summary::*;
pub use gaming::*;
pub use jarvis_frontend::*;
pub use project::*;

pub const GAMING_PAUSE_ACTION: &str = "idea.gaming.pause_own_jobs";
pub const GAMING_RESUME_ACTION: &str = "idea.gaming.resume_own_jobs";
pub const PROJECT_FOLDER_ACTION: &str = "idea.project.open_folder";
pub const PROJECT_TERMINAL_ACTION: &str = "idea.project.open_terminal";
pub const PROJECT_WORKSPACE_ACTION: &str = "idea.project.open_workspace";
pub const PROJECT_AUDIO_ACTION: &str = "idea.project.set_audio";
pub const BACKUP_COPY_ACTION: &str = "idea.backup.copy";
pub const BACKUP_PRUNE_ACTION: &str = "idea.backup.prune";
pub const ALERT_NOTIFY_ACTION: &str = "idea.alert.notify";

pub const IDEA_ACTION_KINDS: &[&str] = &[
    GAMING_PAUSE_ACTION,
    GAMING_RESUME_ACTION,
    PROJECT_FOLDER_ACTION,
    PROJECT_TERMINAL_ACTION,
    PROJECT_WORKSPACE_ACTION,
    PROJECT_AUDIO_ACTION,
    BACKUP_COPY_ACTION,
    BACKUP_PRUNE_ACTION,
    ALERT_NOTIFY_ACTION,
];

pub const EXAMPLE_ACTION_KINDS: &[&str] = &[
    "example.rename_by_date",
    "example.sort_downloads",
    "example.copy_to_backup",
    "example.archive_old_files",
    "example.open_project",
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IdeaError {
    message: String,
}

impl IdeaError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for IdeaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for IdeaError {}

impl From<ActionError> for IdeaError {
    fn from(value: ActionError) -> Self {
        Self::new(value.to_string())
    }
}

impl From<crate::engine::CoreError> for IdeaError {
    fn from(value: crate::engine::CoreError) -> Self {
        Self::new(value.to_string())
    }
}

impl From<IdeaError> for ActionError {
    fn from(value: IdeaError) -> Self {
        Self::new(value.to_string())
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct IdeaPolicy;

impl IdeaPolicy {
    fn evaluate(&self, action: &Action) -> Result<(Permission, ActionPreview), ActionError> {
        let (capability, resource, summary, undo_notes) = match action.kind.as_str() {
            GAMING_PAUSE_ACTION | GAMING_RESUME_ACTION => {
                let pause = action.kind.as_str() == GAMING_PAUSE_ACTION;
                validate_gaming(action, pause)?;
                let game_id = required_text(action, "game_id")?;
                let (summary, undo) = if pause {
                    (
                        format!("Pause only LyfeOS updates, backups, and indexing for game {game_id}"),
                        "Resume only the same three LyfeOS-owned jobs after a new approved request.",
                    )
                } else {
                    (
                        format!("Restore only LyfeOS updates, backups, and indexing after game {game_id}"),
                        "Pause only the same three LyfeOS-owned jobs after a new approved request.",
                    )
                };
                (
                    "automation.own_jobs.gaming_mode",
                    OWN_GAMING_RESOURCE.to_owned(),
                    summary,
                    undo.to_owned(),
                )
            }
            PROJECT_FOLDER_ACTION
            | PROJECT_TERMINAL_ACTION
            | PROJECT_WORKSPACE_ACTION
            | PROJECT_AUDIO_ACTION => {
                let target = required_text(action, "target")?;
                let (capability, verb, undo) = match action.kind.as_str() {
                    PROJECT_FOLDER_ACTION => (
                        "project.folder.open",
                        "Open project folder",
                        "Close only the folder window created by this action, if supported.",
                    ),
                    PROJECT_TERMINAL_ACTION => (
                        "project.terminal.open",
                        "Open terminal session",
                        "Close only the recorded terminal session; do not kill unrelated terminals.",
                    ),
                    PROJECT_WORKSPACE_ACTION => (
                        "project.workspace.open",
                        "Open workspace layout",
                        "Restore the recorded prior layout and close only created windows where supported.",
                    ),
                    PROJECT_AUDIO_ACTION => (
                        "project.audio.set",
                        "Set audio output to",
                        "Restore the recorded previous audio output; do not change unrelated devices.",
                    ),
                    _ => unreachable!(),
                };
                (
                    capability,
                    target.clone(),
                    format!("{verb} {target}"),
                    undo.to_owned(),
                )
            }
            BACKUP_COPY_ACTION => {
                let source = required_text(action, "source")?;
                let destination = required_text(action, "destination")?;
                let expected = required_text(action, "expected_sha256")?;
                validate_sha256(&expected)?;
                validate_bool(action, "verify_sha256", true)?;
                (
                    "backup.folder.copy",
                    format!("{source} -> {destination}"),
                    format!("Copy {source} to {destination} and verify destination SHA-256 {expected}"),
                    "Remove only the recorded destination copy after hash verification; never remove the source.".to_owned(),
                )
            }
            BACKUP_PRUNE_ACTION => {
                let target = required_text(action, "target")?;
                required_text(action, "version_id")?;
                (
                    "backup.version.prune",
                    target.clone(),
                    format!("Permanently prune exact backup version {target}"),
                    "Pruning is high risk and not automatically undoable; restore only from an independent verified copy.".to_owned(),
                )
            }
            ALERT_NOTIFY_ACTION => {
                let sensor = required_text(action, "sensor")?;
                let kind = required_text(action, "alert_kind")?;
                if kind != AlertKind::LowDisk.as_str()
                    && kind != AlertKind::HighTemperature.as_str()
                {
                    return Err(ActionError::new("unknown alert kind"));
                }
                let message = required_text(action, "message")?;
                (
                    "automation.alert.notify",
                    sensor.clone(),
                    format!("Notify {sensor}: {message}"),
                    "Dismiss only the recorded notification; no corrective system action is included.".to_owned(),
                )
            }
            "example.rename_by_date" => {
                let folder = required_text(action, "folder")?;
                let date = required_text(action, "date_prefix")?;
                (
                    "example.file.rename",
                    folder.clone(),
                    format!("Rename files in {folder} with date prefix {date}"),
                    "Restore every original file name from the action receipt; no files are deleted.".to_owned(),
                )
            }
            "example.sort_downloads" => {
                let folder = required_text(action, "folder")?;
                validate_bool(action, "by_type", true)?;
                (
                    "example.file.organize",
                    folder.clone(),
                    format!("Sort {folder} into reviewed categories without deleting files"),
                    "Move each categorized file back to its recorded original path.".to_owned(),
                )
            }
            "example.copy_to_backup" => {
                let source = required_text(action, "source")?;
                let destination = required_text(action, "destination")?;
                validate_bool(action, "verify_sha256", true)?;
                (
                    "example.file.copy",
                    format!("{source} -> {destination}"),
                    format!("Copy {source} to {destination} and verify SHA-256"),
                    "Remove only the recorded destination copy after hash verification; never remove the source.".to_owned(),
                )
            }
            "example.archive_old_files" => {
                let folder = required_text(action, "folder")?;
                let destination = required_text(action, "destination")?;
                validate_positive_integer(action, "older_than_days")?;
                (
                    "example.file.archive",
                    format!("{folder} -> {destination}"),
                    format!("Move old files from {folder} to {destination} without deletion"),
                    "Move every archived file back to its recorded original path; no retention deletion is included.".to_owned(),
                )
            }
            "example.open_project" => {
                let folder = required_text(action, "folder")?;
                let workspace = required_text(action, "workspace")?;
                let audio = required_text(action, "audio_output")?;
                validate_bool(action, "terminal", true)?;
                (
                    "example.project.open",
                    folder.clone(),
                    format!("Open project {folder} with terminal, workspace {workspace}, and audio {audio}"),
                    "Close only newly created items and restore recorded prior workspace and audio where supported.".to_owned(),
                )
            }
            _ => return Err(ActionError::new("unknown logical idea action")),
        };
        validate_declared(action, capability, &resource)?;
        Ok((
            Permission::new(capability, resource),
            ActionPreview {
                summary,
                undo_notes,
            },
        ))
    }
}

impl ActionPolicy for IdeaPolicy {
    fn required_permission(&self, action: &Action) -> Result<Permission, ActionError> {
        self.evaluate(action).map(|(permission, _)| permission)
    }

    fn describe(&self, action: &Action) -> Result<ActionPreview, ActionError> {
        self.evaluate(action).map(|(_, preview)| preview)
    }
}

pub fn idea_action(
    id: impl Into<crate::model::ActionId>,
    kind: impl Into<crate::model::ActionKind>,
    capability: impl Into<crate::model::CapabilityId>,
    resource: impl Into<crate::model::ResourceId>,
    reason: impl Into<String>,
    summary: impl Into<String>,
    undo: impl Into<String>,
) -> Action {
    let capability = capability.into();
    let resource = resource.into();
    let permission = Permission::new(capability.clone(), resource.clone());
    Action::new(id, kind, permission, reason)
        .with_input("capability", Value::Text(capability.as_str().to_owned()))
        .with_input("resource", Value::Text(resource.as_str().to_owned()))
        .with_input("summary", Value::Text(summary.into()))
        .with_input("undo", Value::Text(undo.into()))
}

fn validate_declared(action: &Action, capability: &str, resource: &str) -> Result<(), ActionError> {
    if required_text(action, "capability")? != capability
        || required_text(action, "resource")? != resource
    {
        return Err(ActionError::new(
            "declared capability/resource inputs do not match the action kind and typed targets",
        ));
    }
    Ok(())
}

fn validate_gaming(action: &Action, pause: bool) -> Result<(), ActionError> {
    let expected_mode = if pause { "started" } else { "exited" };
    if required_text(action, "mode")? != expected_mode {
        return Err(ActionError::new(
            "gaming mode does not match the action kind",
        ));
    }
    required_text(action, "game_id")?;
    let jobs = match action.input.get("jobs") {
        Some(Value::List(jobs)) => jobs
            .iter()
            .map(|job| match job {
                Value::Text(job) => Ok(job.as_str()),
                _ => Err(ActionError::new("gaming jobs must be text")),
            })
            .collect::<Result<Vec<_>, _>>()?,
        _ => return Err(ActionError::new("gaming jobs must be a list")),
    };
    let expected = OwnedJob::ALL.map(|job| job.as_str());
    if jobs != expected {
        return Err(ActionError::new(
            "gaming mode is limited to LyfeOS updates, backups, and indexing",
        ));
    }
    Ok(())
}

fn validate_bool(action: &Action, key: &str, expected: bool) -> Result<(), ActionError> {
    match action.input.get(key) {
        Some(Value::Bool(value)) if *value == expected => Ok(()),
        _ => Err(ActionError::new(format!(
            "action {} requires {key}={expected}",
            action.id
        ))),
    }
}

fn validate_positive_integer(action: &Action, key: &str) -> Result<(), ActionError> {
    match action.input.get(key) {
        Some(Value::Integer(value)) if *value > 0 => Ok(()),
        _ => Err(ActionError::new(format!(
            "action {} requires positive integer input {key}",
            action.id
        ))),
    }
}

fn validate_sha256(value: &str) -> Result<(), ActionError> {
    if value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(ActionError::new(
            "expected_sha256 must be a SHA-256 hex digest",
        ))
    }
}

pub fn receipt_for(action: &Action, summary: impl Into<String>) -> IdeaUndoReceipt {
    let instructions = action
        .input
        .get("undo")
        .and_then(|value| match value {
            Value::Text(text) => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_else(|| "Review the receipt before manual cleanup.".to_owned());
    IdeaUndoReceipt::new(
        action.id.clone(),
        action.kind.as_str(),
        summary,
        instructions,
    )
}

pub trait IdeaUndoVerifier: Send + Sync {
    fn verify(&self, receipt: &IdeaUndoReceipt) -> Result<String, IdeaError>;
}

pub(crate) fn required_text(action: &Action, key: &str) -> Result<String, ActionError> {
    match action.input.get(key) {
        Some(Value::Text(value)) if !value.trim().is_empty() => Ok(value.clone()),
        _ => Err(ActionError::new(format!(
            "action {} requires non-empty text input {key}",
            action.id
        ))),
    }
}
