//! Routines: a few file actions with a name, run by the Automation core only
//! after its dry run was shown and approved.

use automation_core::{
    Action, ActionKind, ActionPolicy, ActionReportStatus, AuditEntry, AuditError, AuditLog,
    BuiltinPolicy, Core, CoreError, ExplicitConsent, MemoryAuditLog, Permission, Plan,
    ProcessWorkerLauncher, RunHandle, RunReport, Trigger, Value, BUILTIN_ACTION_KINDS,
    COPY_ACTION_KIND, MAX_ACTIONS, MOVE_ACTION_KIND, OPEN_ACTION_KIND,
};
use automation_macros::{clean_name, Named};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// After this the history starts a new file, and one old file is kept.
const MAX_HISTORY: u64 = 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Task {
    Open { file: String },
    Copy { file: String, folder: String },
    Move { file: String, folder: String },
}

impl Task {
    /// "Copy report.pdf to Backup"
    pub fn text(&self) -> String {
        let last = |path: &str| {
            let end = path.trim_end_matches(['\\', '/']);
            end.rsplit(['\\', '/']).next().unwrap_or(end).to_owned()
        };
        match self {
            Self::Open { file } => format!("Open {}", last(file)),
            Self::Copy { file, folder } => format!("Copy {} to {}", last(file), last(folder)),
            Self::Move { file, folder } => format!("Move {} to {}", last(file), last(folder)),
        }
    }

    fn action(&self, number: usize) -> Action {
        let (kind, inputs) = match self {
            Self::Open { file } => (OPEN_ACTION_KIND, vec![("path", file)]),
            Self::Copy { file, folder } => {
                (COPY_ACTION_KIND, vec![("source", file), ("folder", folder)])
            }
            Self::Move { file, folder } => {
                (MOVE_ACTION_KIND, vec![("source", file), ("folder", folder)])
            }
        };
        let nothing = Permission::new("none", "none");
        let id = format!("step-{number}");
        let mut action = Action::new(id, kind, nothing, "A step of a routine made by the user");
        for (key, value) in inputs {
            action = action.with_input(key, Value::Text(value.clone()));
        }
        action
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Routine {
    version: u32,
    pub name: String,
    pub tasks: Vec<Task>,
}

impl Named for Routine {
    fn name(&self) -> &str {
        &self.name
    }

    fn check(&self) -> Result<(), String> {
        let good = self.version == 1
            && clean_name(&self.name).as_deref() == Ok(self.name.as_str())
            && self.tasks.len() <= MAX_ACTIONS;
        good.then_some(())
            .ok_or("it is not a routine this version can run".into())
    }
}

impl Routine {
    pub fn new(name: String) -> Self {
        Self {
            version: 1,
            name,
            tasks: Vec::new(),
        }
    }

    pub fn has_room(&self) -> bool {
        self.tasks.len() < MAX_ACTIONS
    }

    /// Checks every step against the files as they are now. Nothing runs.
    pub fn prepare(&self, worker: &Path, history: &Path) -> Result<Prepared, String> {
        let mut actions = Vec::new();
        let mut lines = Vec::new();
        for (number, task) in (1..).zip(&self.tasks) {
            let mut action = task.action(number);
            let wrong = |error| format!("Step {number}, {}: {error}", task.text());
            action.permission = BuiltinPolicy
                .required_permission(&action)
                .map_err(|error| wrong(error.to_string()))?;
            let preview = BuiltinPolicy
                .describe(&action)
                .map_err(|error| wrong(error.to_string()))?;
            lines.push(format!("{number}. {}", plain_paths(&preview.summary)));
            actions.push(action);
        }
        let mut builder = Core::builder(Arc::new(History {
            memory: MemoryAuditLog::default(),
            file: history.to_owned(),
        }));
        let launcher = Arc::new(ProcessWorkerLauncher::new(worker));
        for kind in BUILTIN_ACTION_KINDS {
            builder
                .register_action(
                    ActionKind::new(kind),
                    Arc::new(BuiltinPolicy),
                    launcher.clone(),
                )
                .map_err(|error| error.to_string())?;
        }
        let core = builder.build();
        let plan = Plan::new(
            "routine",
            self.name.clone(),
            Trigger::manual("window", "Run in the Automation window"),
            actions,
        );
        let report = core
            .api()
            .dry_run(&plan)
            .map_err(|error| error.to_string())?;
        if !report.is_executable() {
            let issue = report.issues.first().map(|issue| issue.message.clone());
            return Err(issue.unwrap_or("This routine cannot run".into()));
        }
        Ok(Prepared { core, plan, lines })
    }
}

/// A routine that passed its dry run and waits for a yes.
pub struct Prepared {
    core: Core,
    plan: Plan,
    /// What will happen, one line for each step.
    pub lines: Vec<String>,
}

impl Prepared {
    /// Call only after the user saw `lines` and said yes.
    pub fn approve_and_run(&self) -> Result<RunHandle, CoreError> {
        let ids: Vec<_> = self
            .plan
            .actions
            .iter()
            .map(|action| action.id.clone())
            .collect();
        let consent = ExplicitConsent::new("window user");
        let approval = self
            .core
            .approval_authority()
            .approve(&self.plan, &ids, consent)?;
        self.core.api().start(approval)
    }

    pub fn stop(&self) {
        // The stop itself always works; only writing it down can fail.
        let _ = self.core.api().emergency_stop();
    }
}

/// How each step went: `None` when it did not run.
pub fn outcomes(report: &RunReport) -> Vec<Option<Result<(), String>>> {
    let outcome = |action: &automation_core::ActionReport| match action.status {
        ActionReportStatus::Succeeded => Some(Ok(())),
        ActionReportStatus::NotRun => None,
        ActionReportStatus::Failed | ActionReportStatus::Indeterminate => {
            Some(Err(plain_paths(&action.message)))
        }
    };
    report.actions.iter().map(outcome).collect()
}

/// Without the `\\?\` that Windows puts before a full path.
fn plain_paths(text: &str) -> String {
    text.replace(r"\\?\UNC\", r"\\").replace(r"\\?\", "")
}

/// The core's audit trail, also written to a file that outlives the window.
struct History {
    memory: MemoryAuditLog,
    file: PathBuf,
}

impl AuditLog for History {
    fn append(&self, entry: AuditEntry) -> Result<(), AuditError> {
        let write = || {
            if let Some(folder) = self.file.parent() {
                fs::create_dir_all(folder)?;
            }
            if fs::metadata(&self.file).is_ok_and(|file| file.len() > MAX_HISTORY) {
                fs::rename(&self.file, self.file.with_extension("old.txt"))?;
            }
            let action = entry.action_id.as_ref().map_or("", |id| id.as_str());
            // {:?} keeps every entry on one line.
            let line = format!(
                "{}\t{:?}\t{action}\t{:?}\n",
                entry.timestamp_unix_ms, entry.event, entry.detail
            );
            let mut file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.file)?;
            file.write_all(line.as_bytes())
        };
        write().map_err(|error: std::io::Error| {
            AuditError::new(format!("Could not write the history: {error}"))
        })?;
        self.memory.append(entry)
    }

    fn entries(&self) -> Result<Vec<AuditEntry>, AuditError> {
        self.memory.entries()
    }
}
