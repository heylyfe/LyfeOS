//! Per-project workspaces: one action that arranges windows and asks
//! other LyfeOS apps to do their part. The other apps plug in through
//! these traits, so this crate depends on none of them.

use crate::apply::{execute, plan, ApplyReport, Plan};
use crate::desktop::Desktop;
use crate::safety::DenyList;
use crate::workspace::Workspace;
use serde::{Deserialize, Serialize};

/// Implemented by an adapter over the Terminal app (project sessions).
pub trait TerminalSessions {
    /// Launch a saved session. Ok carries a short human summary.
    fn launch(&mut self, session: &str) -> Result<String, String>;
}

/// Implemented by an adapter over the Audio app (application presets).
pub trait AudioPresets {
    fn apply_preset(&mut self, preset: &str) -> Result<String, String>;
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub name: String,
    /// Name of a workspace in the same set.
    pub workspace: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_preset: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepResult {
    Done(String),
    Failed(String),
    /// The project asks for it but no adapter is connected.
    NotConnected,
    /// The project does not use this step.
    NotUsed,
}

impl From<Result<String, String>> for StepResult {
    fn from(r: Result<String, String>) -> Self {
        match r {
            Ok(s) => Self::Done(s),
            Err(e) => Self::Failed(e),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectReport {
    pub layout: Result<ApplyReport, String>,
    pub terminal: StepResult,
    pub audio: StepResult,
}

#[derive(Default)]
pub struct Integrations<'a> {
    pub terminal: Option<&'a mut dyn TerminalSessions>,
    pub audio: Option<&'a mut dyn AudioPresets>,
}

impl Project {
    fn workspace<'a>(&self, all: &'a [Workspace]) -> Result<&'a Workspace, String> {
        all.iter()
            .find(|w| w.name.eq_ignore_ascii_case(&self.workspace))
            .ok_or_else(|| {
                format!(
                    "project {:?} names workspace {:?}, which does not exist",
                    self.name, self.workspace
                )
            })
    }

    /// Dry run for Automation: the layout plan plus the other steps, in
    /// plain words. Moves nothing and calls no adapter.
    pub fn preview(
        &self,
        all: &[Workspace],
        desk: &dyn Desktop,
        deny: &DenyList,
    ) -> Result<(Plan, Vec<String>), String> {
        let ws = self.workspace(all)?;
        let p = plan(ws, desk, deny).map_err(|e| e.to_string())?;
        let mut steps = vec![format!(
            "arrange {} window(s) with workspace {:?}",
            p.moves.iter().filter(|m| m.target.is_ok()).count(),
            ws.name
        )];
        if p.blocked_by_fullscreen_game {
            steps[0] = "skip the layout: a fullscreen game is running".into();
        }
        if let Some(s) = &self.terminal_session {
            steps.push(format!("launch terminal session {s:?}"));
        }
        if let Some(a) = &self.audio_preset {
            steps.push(format!("apply audio preset {a:?}"));
        }
        Ok((p, steps))
    }

    /// Arrange windows first, then terminal, then audio. A failed step does
    /// not stop the others; every step reports on its own.
    pub fn activate(
        &self,
        all: &[Workspace],
        desk: &mut dyn Desktop,
        deny: &DenyList,
        with: Integrations<'_>,
    ) -> ProjectReport {
        let layout = self
            .workspace(all)
            .and_then(|ws| plan(ws, &*desk, deny).map_err(|e| e.to_string()))
            .map(|p| execute(p, desk));
        let terminal = match (&self.terminal_session, with.terminal) {
            (None, _) => StepResult::NotUsed,
            (Some(_), None) => StepResult::NotConnected,
            (Some(s), Some(t)) => t.launch(s).into(),
        };
        let audio = match (&self.audio_preset, with.audio) {
            (None, _) => StepResult::NotUsed,
            (Some(_), None) => StepResult::NotConnected,
            (Some(s), Some(a)) => a.apply_preset(s).into(),
        };
        ProjectReport {
            layout,
            terminal,
            audio,
        }
    }
}

/// Check projects against the workspace set: unique names, each names an
/// existing workspace.
pub fn validate_projects(projects: &[Project], all: &[Workspace]) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for p in projects {
        if p.name.trim().is_empty() {
            return Err("a project has an empty name".into());
        }
        if !seen.insert(p.name.to_lowercase()) {
            return Err(format!("two projects are called {:?}", p.name));
        }
        p.workspace(all)?;
    }
    Ok(())
}
