use crate::model::{Plan, Trigger, Value};

use super::{
    idea_action, IdeaError, PROJECT_AUDIO_ACTION, PROJECT_FOLDER_ACTION, PROJECT_TERMINAL_ACTION,
    PROJECT_WORKSPACE_ACTION,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectRequest {
    pub folder: String,
    pub terminal_session: String,
    pub workspace_layout: String,
    pub audio_output: String,
}

impl ProjectRequest {
    pub fn validate(&self) -> Result<(), IdeaError> {
        for (name, value) in [
            ("folder", &self.folder),
            ("terminal session", &self.terminal_session),
            ("workspace layout", &self.workspace_layout),
            ("audio output", &self.audio_output),
        ] {
            if value.trim().is_empty() {
                return Err(IdeaError::new(format!("project {name} must be non-empty")));
            }
        }
        Ok(())
    }
}

pub trait ProjectFolderPort: Send + Sync {
    fn open_folder(&self, request: &ProjectRequest) -> Result<(), IdeaError>;
}

pub trait TerminalSessionPort: Send + Sync {
    fn open_terminal(&self, request: &ProjectRequest) -> Result<(), IdeaError>;
}

pub trait WorkspaceLayoutPort: Send + Sync {
    fn open_workspace(&self, request: &ProjectRequest) -> Result<(), IdeaError>;
}

pub trait AudioOutputPort: Send + Sync {
    fn set_audio_output(&self, request: &ProjectRequest) -> Result<(), IdeaError>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ProjectOpenPlanner;

impl ProjectOpenPlanner {
    pub fn plan(&self, request: &ProjectRequest) -> Result<Plan, IdeaError> {
        request.validate()?;
        let folder = idea_action(
            "project-folder",
            PROJECT_FOLDER_ACTION,
            "project.folder.open",
            request.folder.clone(),
            "Open only the reviewed project folder",
            format!("Open project folder {}", request.folder),
            "Close only the folder window created by this action, if the host supports it.",
        )
        .with_input("target", Value::Text(request.folder.clone()));
        let terminal = idea_action(
            "project-terminal",
            PROJECT_TERMINAL_ACTION,
            "project.terminal.open",
            request.terminal_session.clone(),
            "Open only the reviewed terminal session",
            format!("Open terminal session {}", request.terminal_session),
            "Close only the terminal session recorded in the receipt; do not kill unrelated terminals.",
        )
        .with_input("target", Value::Text(request.terminal_session.clone()));
        let workspace = idea_action(
            "project-workspace",
            PROJECT_WORKSPACE_ACTION,
            "project.workspace.open",
            request.workspace_layout.clone(),
            "Open only the reviewed workspace layout",
            format!("Open workspace layout {}", request.workspace_layout),
            "Restore the recorded prior layout where supported; close only windows created by this action.",
        )
        .with_input("target", Value::Text(request.workspace_layout.clone()));
        let audio = idea_action(
            "project-audio",
            PROJECT_AUDIO_ACTION,
            "project.audio.set",
            request.audio_output.clone(),
            "Set only the reviewed project audio output",
            format!("Set audio output to {}", request.audio_output),
            "Restore the recorded previous audio output; never change unrelated audio devices.",
        )
        .with_input("target", Value::Text(request.audio_output.clone()));
        Ok(Plan::new(
            "project-open",
            "Open reviewed project environment",
            Trigger::manual("project-open", "Open project"),
            vec![folder, terminal, workspace, audio],
        ))
    }
}
