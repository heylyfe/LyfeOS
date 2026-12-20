//! Append-only, hash-chained audit log (JSON Lines).
//!
//! Every record carries the SHA-256 of the previous record's line, so editing,
//! deleting or reordering lines is detected by `verify_chain`. Only the broker
//! writes the log; sandbox accounts get no access to its folder.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Hash used as `prev` for the first record of a chain.
pub const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// What happened. Never contains file contents, secrets or keystrokes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum AuditEvent {
    SessionStarted {
        session: String,
        profile: String,
        kind: String,
    },
    SessionEnded {
        session: String,
    },
    GrantRequested {
        session: String,
        permission: String,
        detail: String,
    },
    GrantDecided {
        session: String,
        permission: String,
        allowed: bool,
        by: String,
    },
    ProcessStarted {
        session: String,
        pid: u32,
        image: String,
    },
    ProcessExited {
        session: String,
        pid: u32,
        exit_code: Option<i32>,
    },
    CapsChanged {
        session: String,
        cpu_percent: u8,
        memory_mib: u32,
        reason: String,
    },
    CapHit {
        session: String,
        cap: String,
    },
    GpuViolation {
        session: String,
        pid: u32,
        adapter: String,
    },
    ToolStarted {
        session: String,
        tool: String,
        version: String,
    },
    ToolRefused {
        session: String,
        tool: String,
        reason: String,
    },
    EgressRefused {
        session: String,
        host: String,
        reason: String,
    },
    EmergencyStop {
        session: String,
        trigger: String,
        millis_to_clear: u64,
        survivors_after_hard_stop: u32,
        swept: u32,
    },
    PersistenceFound {
        session: String,
        kind: String,
        name: String,
    },
    /// The log ended in a line cut off mid-write (crash or power loss). That
    /// tail was dropped; everything before it verified.
    RecoveredAfterTruncation {
        dropped_bytes: u64,
    },
}

/// One line of the log.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRecord {
    pub seq: u64,
    /// Milliseconds since the Unix epoch, from the broker's clock.
    pub time_ms: u64,
    pub prev: String,
    pub event: AuditEvent,
}

/// Where records go.
pub trait AuditSink {
    fn append(&mut self, time_ms: u64, event: AuditEvent) -> io::Result<AuditRecord>;
}

fn line_hash(line: &str) -> String {
    Sha256::digest(line.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn next_record(seq: u64, prev: &str, time_ms: u64, event: AuditEvent) -> (AuditRecord, String) {
    let record = AuditRecord {
        seq,
        time_ms,
        prev: prev.to_string(),
        event,
    };
    let line = serde_json::to_string(&record).expect("audit records always serialise");
    (record, line)
}

/// In-memory sink for tests and for the fake launcher.
#[derive(Default, Debug)]
pub struct MemorySink {
    lines: Vec<String>,
}

impl MemorySink {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn lines(&self) -> &[String] {
        &self.lines
    }
    pub fn lines_mut(&mut self) -> &mut Vec<String> {
        &mut self.lines
    }
    pub fn events(&self) -> Vec<AuditEvent> {
        self.lines
            .iter()
            .map(|l| {
                serde_json::from_str::<AuditRecord>(l)
                    .expect("own lines parse")
                    .event
            })
            .collect()
    }
}

impl AuditSink for MemorySink {
    fn append(&mut self, time_ms: u64, event: AuditEvent) -> io::Result<AuditRecord> {
        let prev = self
            .lines
            .last()
            .map(|l| line_hash(l))
            .unwrap_or_else(|| GENESIS.to_string());
        let (record, line) = next_record(self.lines.len() as u64, &prev, time_ms, event);
        self.lines.push(line);
        Ok(record)
    }
}

/// File sink: one JSONL file, opened for append on every write and flushed.
#[derive(Debug)]
pub struct FileSink {
    path: PathBuf,
    seq: u64,
    prev: String,
}

impl FileSink {
    /// Opens (or creates) a log and continues its chain. Fails if the existing
    /// file does not verify, so a tampered log is never silently extended.
    ///
    /// One exception: a last line with no newline was cut off mid-write by a
    /// crash. If every complete line before it verifies, that tail is dropped
    /// and a [`AuditEvent::RecoveredAfterTruncation`] record is appended, so
    /// the loss stays visible. Damage anywhere else still fails.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        let complete = text.rfind('\n').map_or(0, |i| i + 1);
        let lines: Vec<&str> = text[..complete].lines().collect();
        verify_chain(&lines)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{e:?}")))?;
        let (seq, prev) = match lines.last() {
            Some(last) => (lines.len() as u64, line_hash(last)),
            None => (0, GENESIS.to_string()),
        };
        let mut sink = Self { path, seq, prev };
        let dropped = (text.len() - complete) as u64;
        if dropped > 0 {
            let file = OpenOptions::new().write(true).open(&sink.path)?;
            file.set_len(complete as u64)?;
            file.sync_data()?;
            let now_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64);
            sink.append(
                now_ms,
                AuditEvent::RecoveredAfterTruncation {
                    dropped_bytes: dropped,
                },
            )?;
        }
        Ok(sink)
    }
}

impl AuditSink for FileSink {
    fn append(&mut self, time_ms: u64, event: AuditEvent) -> io::Result<AuditRecord> {
        let (record, line) = next_record(self.seq, &self.prev, time_ms, event);
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        f.write_all(line.as_bytes())?;
        f.write_all(b"\n")?;
        f.sync_data()?;
        self.seq += 1;
        self.prev = line_hash(&line);
        Ok(record)
    }
}

/// Where a chain first breaks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChainError {
    Unparseable {
        line: usize,
    },
    WrongSequence {
        line: usize,
        expected: u64,
        found: u64,
    },
    BrokenLink {
        line: usize,
    },
}

/// Checks a whole log. `Ok(n)` is the number of records.
pub fn verify_chain<S: AsRef<str>>(lines: &[S]) -> Result<usize, ChainError> {
    let mut prev = GENESIS.to_string();
    for (i, line) in lines.iter().enumerate() {
        let line = line.as_ref();
        let record: AuditRecord =
            serde_json::from_str(line).map_err(|_| ChainError::Unparseable { line: i })?;
        if record.seq != i as u64 {
            return Err(ChainError::WrongSequence {
                line: i,
                expected: i as u64,
                found: record.seq,
            });
        }
        if record.prev != prev {
            return Err(ChainError::BrokenLink { line: i });
        }
        prev = line_hash(line);
    }
    Ok(lines.len())
}
