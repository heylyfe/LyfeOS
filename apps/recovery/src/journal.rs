use crate::model::Expected;
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const JOURNAL_FORMAT: &str = "recovery-journal-v1";

/// One line of the append-only recovery journal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "entry", rename_all = "snake_case")]
pub enum JournalEntry {
    /// Written before a step acts.
    Intent {
        format: String,
        plan: String,
        step: usize,
        action: String,
        expected: Expected,
    },
    /// Written after a step was re-read and judged.
    Outcome {
        format: String,
        plan: String,
        step: usize,
        outcome: String,
        observed: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JournalError {
    pub message: String,
}

impl JournalError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for JournalError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for JournalError {}

/// Parsed journal. Lines that do not parse are kept as `(line number, error)`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JournalContents {
    pub entries: Vec<JournalEntry>,
    pub corrupt: Vec<(usize, String)>,
}

impl JournalContents {
    pub fn parse(text: &str) -> Self {
        let mut contents = Self::default();
        for (index, line) in text.split('\n').enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<JournalEntry>(line) {
                Ok(entry) => {
                    let format = match &entry {
                        JournalEntry::Intent { format, .. }
                        | JournalEntry::Outcome { format, .. } => format,
                    };
                    if format == JOURNAL_FORMAT {
                        contents.entries.push(entry);
                    } else {
                        contents
                            .corrupt
                            .push((index + 1, format!("unknown journal format {format:?}")));
                    }
                }
                Err(error) => contents.corrupt.push((index + 1, error.to_string())),
            }
        }
        contents
    }

    /// Intents that never got an outcome: the process stopped mid-step.
    pub fn interrupted(&self) -> Vec<(String, usize, String, Expected)> {
        let mut open = Vec::new();
        for entry in &self.entries {
            match entry {
                JournalEntry::Intent {
                    plan,
                    step,
                    action,
                    expected,
                    ..
                } => open.push((plan.clone(), *step, action.clone(), expected.clone())),
                JournalEntry::Outcome { plan, step, .. } => {
                    open.retain(|(open_plan, open_step, _, _)| {
                        !(open_plan == plan && open_step == step)
                    });
                }
            }
        }
        open
    }
}

/// Append-only storage for journal lines.
pub trait Journal {
    fn append(&mut self, entry: &JournalEntry) -> Result<(), JournalError>;
    fn read(&mut self) -> Result<JournalContents, JournalError>;
}

/// JSON lines file, synced after every line. Never rewritten or truncated.
#[derive(Clone, Debug)]
pub struct FileJournal {
    path: PathBuf,
}

impl FileJournal {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Journal for FileJournal {
    fn append(&mut self, entry: &JournalEntry) -> Result<(), JournalError> {
        let mut line = serde_json::to_string(entry)
            .map_err(|error| JournalError::new(format!("encoding journal entry: {error}")))?;
        line.push('\n');
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|error| {
                    JournalError::new(format!("creating {}: {error}", parent.display()))
                })?;
            }
        }
        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .append(true)
            .open(&self.path)
            .map_err(|error| {
                JournalError::new(format!("opening {}: {error}", self.path.display()))
            })?;
        // A crash mid-write leaves a last line without '\n'; without this the
        // next entry would be glued onto it and lost as one corrupt line.
        if ends_without_newline(&mut file).map_err(|error| {
            JournalError::new(format!("reading {}: {error}", self.path.display()))
        })? {
            line.insert(0, '\n');
        }
        file.write_all(line.as_bytes())
            .and_then(|_| file.sync_all())
            .map_err(|error| JournalError::new(format!("writing {}: {error}", self.path.display())))
    }

    fn read(&mut self) -> Result<JournalContents, JournalError> {
        match fs::read(&self.path) {
            Ok(bytes) => Ok(JournalContents::parse(&String::from_utf8_lossy(&bytes))),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(JournalContents::default()),
            Err(error) => Err(JournalError::new(format!(
                "reading {}: {error}",
                self.path.display()
            ))),
        }
    }
}

fn ends_without_newline(file: &mut fs::File) -> std::io::Result<bool> {
    if file.metadata()?.len() == 0 {
        return Ok(false);
    }
    let mut last = [0_u8; 1];
    file.seek(SeekFrom::End(-1))?;
    file.read_exact(&mut last)?;
    Ok(last[0] != b'\n')
}

/// In-memory journal for tests and previews. Raw lines can be injected to
/// simulate corruption, and appends can be made to fail.
#[derive(Clone, Debug, Default)]
pub struct MemoryJournal {
    lines: Vec<String>,
    fail_appends_after: Option<usize>,
}

impl MemoryJournal {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    pub fn push_raw_line(&mut self, line: impl Into<String>) {
        self.lines.push(line.into());
    }

    /// Allow this many more successful appends, then fail every append.
    pub fn fail_appends_after(&mut self, successes: usize) {
        self.fail_appends_after = Some(self.lines.len() + successes);
    }
}

impl Journal for MemoryJournal {
    fn append(&mut self, entry: &JournalEntry) -> Result<(), JournalError> {
        if let Some(limit) = self.fail_appends_after {
            if self.lines.len() >= limit {
                return Err(JournalError::new("injected journal write failure"));
            }
        }
        let line = serde_json::to_string(entry)
            .map_err(|error| JournalError::new(format!("encoding journal entry: {error}")))?;
        self.lines.push(line);
        Ok(())
    }

    fn read(&mut self) -> Result<JournalContents, JournalError> {
        Ok(JournalContents::parse(&self.lines.join("\n")))
    }
}
