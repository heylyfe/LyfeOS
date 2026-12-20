//! Append-only JSON-lines journal, one file per unit. Each intent is
//! written and flushed before its change, so undo always knows every change
//! that may have happened.

use crate::error::SetupError;
use crate::host::{Host, RegValue};
use crate::plan::Action;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub(crate) const FORMAT: &str = "lyfeos-setup-journal-v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "record", rename_all = "snake_case")]
pub(crate) enum Record {
    Begin {
        format: String,
        name: String,
        version: String,
        plan: String,
        entry: Option<PathBuf>,
        /// Name shown to the user (component name or feature label).
        #[serde(default)]
        display: String,
    },
    Intent {
        action: Action,
        /// Registry value before the change (None = absent).
        #[serde(default)]
        previous: Option<RegValue>,
        /// Registry keys this change creates, deepest first.
        #[serde(default)]
        created_keys: Vec<String>,
    },
    /// Install finished and was verified.
    Commit,
    /// Removal started; finishing it is safe to repeat.
    Removing { remove_data: bool },
    /// The line before this one was torn by a crash and is not a record.
    Torn,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Journal {
    pub version: String,
    pub plan: String,
    pub entry: Option<PathBuf>,
    pub display: String,
    pub intents: Vec<Record>,
    pub committed: bool,
    pub removing: Option<bool>,
    /// The file ends in a torn line; call [`seal_torn`] before appending.
    pub torn: bool,
}

impl Journal {
    pub fn actions(&self) -> Vec<Action> {
        self.intents
            .iter()
            .filter_map(|r| match r {
                Record::Intent { action, .. } => Some(action.clone()),
                _ => None,
            })
            .collect()
    }
}

pub(crate) fn append(host: &mut dyn Host, path: &Path, record: &Record) -> Result<(), SetupError> {
    let line = serde_json::to_string(record).expect("record serialises");
    host.append_line(path, &line)
        .map_err(|e| SetupError::Io(format!("journal {}: {e}", path.display())))
}

/// Ends a torn last line and marks it, so later appends stay readable.
pub(crate) fn seal_torn(host: &mut dyn Host, path: &Path) -> Result<(), SetupError> {
    let line = format!(
        "\n{}",
        serde_json::to_string(&Record::Torn).expect("serialises")
    );
    host.append_line(path, &line)
        .map_err(|e| SetupError::Io(format!("journal {}: {e}", path.display())))
}

/// Reads a journal. A torn last line (power loss mid-append) is ignored:
/// its change had not started. Damage anywhere else is refused, not guessed.
pub(crate) fn read(host: &dyn Host, path: &Path) -> Result<Journal, SetupError> {
    let bytes = host
        .read(path)
        .map_err(|e| SetupError::Io(format!("journal {}: {e}", path.display())))?;
    let text = String::from_utf8_lossy(&bytes);
    let complete = text.ends_with('\n');
    let lines: Vec<&str> = text.split('\n').filter(|l| !l.is_empty()).collect();
    let mut journal = Journal::default();
    for (i, line) in lines.iter().enumerate() {
        let record: Record = match serde_json::from_str(line) {
            Ok(r) => r,
            Err(_) if i + 1 == lines.len() && !complete => {
                journal.torn = true;
                break;
            }
            Err(_)
                if lines.get(i + 1).and_then(|l| serde_json::from_str(l).ok())
                    == Some(Record::Torn) =>
            {
                continue;
            }
            Err(_) => {
                return Err(SetupError::JournalCorrupt {
                    journal: path.display().to_string(),
                    line: i + 1,
                })
            }
        };
        if record == Record::Torn {
            continue;
        }
        if (i == 0) != matches!(record, Record::Begin { .. }) {
            return Err(SetupError::JournalCorrupt {
                journal: path.display().to_string(),
                line: i + 1,
            });
        }
        match record {
            Record::Begin {
                format,
                version,
                plan,
                entry,
                display,
                ..
            } => {
                if format != FORMAT {
                    return Err(SetupError::JournalCorrupt {
                        journal: path.display().to_string(),
                        line: i + 1,
                    });
                }
                journal.version = version;
                journal.plan = plan;
                journal.entry = entry;
                journal.display = display;
            }
            r @ Record::Intent { .. } => journal.intents.push(r),
            Record::Commit => journal.committed = true,
            Record::Torn => {}
            Record::Removing { remove_data } => {
                journal.removing = Some(journal.removing.unwrap_or(false) || remove_data)
            }
        }
    }
    Ok(journal)
}
