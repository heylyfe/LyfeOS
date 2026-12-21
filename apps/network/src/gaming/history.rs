use std::collections::VecDeque;
use std::error::Error;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, SystemTimeError, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use super::{GamingHealthSnapshot, GamingHealthState};

pub const HEALTH_HISTORY_FORMAT_VERSION: u32 = 1;
pub const HEALTH_HISTORY_MAX_AGE_SECS: u64 = 7 * 24 * 60 * 60;
pub const HEALTH_HISTORY_QUERY_WINDOW_SECS: u64 = 5 * 60;
pub const HEALTH_HISTORY_MAX_ENTRIES: usize = 302_400;
pub const HEALTH_HISTORY_MAX_BYTES: usize = 128 * 1024 * 1024;

const HEALTH_HISTORY_COMPACTION_SLACK: usize = 8 * 1024 * 1024;
const HEALTH_HISTORY_MAX_FUTURE_SKEW_SECS: u64 = 5 * 60;
const HEALTH_HISTORY_MAX_TARGET_CHARS: usize = 512;
const HEALTH_HISTORY_MAX_REASON_CHARS: usize = 4096;
const HEALTH_HISTORY_MAX_ENTRY_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug)]
struct HistoryPolicy {
    max_age_secs: u64,
    max_entries: usize,
    max_bytes: usize,
    compaction_slack: usize,
}

impl Default for HistoryPolicy {
    fn default() -> Self {
        Self {
            max_age_secs: HEALTH_HISTORY_MAX_AGE_SECS,
            max_entries: HEALTH_HISTORY_MAX_ENTRIES,
            max_bytes: HEALTH_HISTORY_MAX_BYTES,
            compaction_slack: HEALTH_HISTORY_COMPACTION_SLACK,
        }
    }
}

impl HistoryPolicy {
    fn validate(self) -> Result<(), HistoryError> {
        if self.max_age_secs == 0 || self.max_age_secs > HEALTH_HISTORY_MAX_AGE_SECS {
            return Err(HistoryError::InvalidPolicy(
                "history age must be positive and no greater than seven days",
            ));
        }
        if self.max_entries == 0 || self.max_bytes == 0 || self.compaction_slack == 0 {
            return Err(HistoryError::InvalidPolicy(
                "history entry, byte, and compaction limits must be positive",
            ));
        }
        Ok(())
    }

    fn physical_limit(self) -> usize {
        self.max_bytes
            .saturating_add(self.compaction_slack)
            .saturating_add(HEALTH_HISTORY_MAX_ENTRY_BYTES)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HealthHistoryEntry {
    pub format_version: u32,
    pub recorded_at_unix_seconds: u64,
    pub sequence: u64,
    pub target: String,
    pub state: Option<GamingHealthState>,
    pub reason: String,
    pub fresh: bool,
    pub samples: usize,
    pub replies: usize,
    pub timeouts: usize,
    pub errors: usize,
    pub mean_rtt_ms: Option<u64>,
    pub p95_rtt_ms: Option<u64>,
    pub jitter_ms: Option<u64>,
    pub timeout_ratio: Option<f64>,
    pub error_ratio: Option<f64>,
}

impl HealthHistoryEntry {
    pub fn from_snapshot(
        snapshot: &GamingHealthSnapshot,
        recorded_at_unix_seconds: u64,
    ) -> Result<Self, HistoryError> {
        let entry = Self {
            format_version: HEALTH_HISTORY_FORMAT_VERSION,
            recorded_at_unix_seconds,
            sequence: snapshot.sequence,
            target: snapshot.target.to_string(),
            state: snapshot.state,
            reason: snapshot.reason.clone(),
            fresh: snapshot.fresh,
            samples: snapshot.samples,
            replies: snapshot.replies,
            timeouts: snapshot.timeouts,
            errors: snapshot.errors,
            mean_rtt_ms: duration_millis(snapshot.mean_rtt),
            p95_rtt_ms: duration_millis(snapshot.p95_rtt),
            jitter_ms: duration_millis(snapshot.jitter),
            timeout_ratio: snapshot.timeout_ratio,
            error_ratio: snapshot.error_ratio,
        };
        entry.validate()?;
        Ok(entry)
    }

    fn validate(&self) -> Result<(), HistoryError> {
        if self.format_version != HEALTH_HISTORY_FORMAT_VERSION {
            return Err(HistoryError::InvalidEntry(format!(
                "unsupported format version {}",
                self.format_version
            )));
        }
        validate_text(
            &self.target,
            HEALTH_HISTORY_MAX_TARGET_CHARS,
            "target",
            false,
        )?;
        validate_text(
            &self.reason,
            HEALTH_HISTORY_MAX_REASON_CHARS,
            "reason",
            true,
        )?;
        let outcomes = self
            .replies
            .checked_add(self.timeouts)
            .and_then(|count| count.checked_add(self.errors))
            .ok_or_else(|| HistoryError::InvalidEntry("outcome counts overflowed".to_string()))?;
        if outcomes != self.samples {
            return Err(HistoryError::InvalidEntry(
                "sample count does not equal the sum of outcomes".to_string(),
            ));
        }
        if self.state.is_some() && !self.fresh {
            return Err(HistoryError::InvalidEntry(
                "a stale snapshot cannot have a health verdict".to_string(),
            ));
        }
        for ratio in [self.timeout_ratio, self.error_ratio].into_iter().flatten() {
            if !ratio.is_finite() || !(0.0..=1.0).contains(&ratio) {
                return Err(HistoryError::InvalidEntry(
                    "ratios must be finite and between zero and one".to_string(),
                ));
            }
        }
        Ok(())
    }

    fn to_line(&self) -> Result<Vec<u8>, HistoryError> {
        self.validate()?;
        let mut line = serde_json::to_vec(self)?;
        line.push(b'\n');
        if line.len() > HEALTH_HISTORY_MAX_ENTRY_BYTES {
            return Err(HistoryError::EntryTooLarge {
                actual: line.len(),
                maximum: HEALTH_HISTORY_MAX_ENTRY_BYTES,
            });
        }
        Ok(line)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct HealthHistorySummary {
    pub queried_at_unix_seconds: u64,
    pub target: Option<String>,
    pub state: Option<GamingHealthState>,
    pub explanation: String,
    pub snapshot_count: usize,
    pub good_count: usize,
    pub unstable_count: usize,
    pub bad_count: usize,
    pub unknown_count: usize,
    pub nearest: Option<HealthHistoryEntry>,
    pub nearest_distance_seconds: Option<u64>,
    pub skipped_lines: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HealthHistoryAppendReport {
    pub retained_entries: usize,
    pub physical_bytes: usize,
    pub compacted: bool,
    pub skipped_lines: usize,
}

#[derive(Clone, Debug)]
struct StoredEntry {
    entry: HealthHistoryEntry,
    bytes: usize,
}

#[derive(Debug)]
pub struct HealthHistoryFile {
    path: PathBuf,
    policy: HistoryPolicy,
    entries: VecDeque<StoredEntry>,
    logical_bytes: usize,
    physical_bytes: usize,
    skipped_lines: usize,
    force_compact: bool,
}

impl HealthHistoryFile {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, HistoryError> {
        Self::open_at(path, unix_time_seconds()?)
    }

    pub fn open_at(path: impl Into<PathBuf>, now_unix_seconds: u64) -> Result<Self, HistoryError> {
        Self::open_at_with_policy(path, now_unix_seconds, HistoryPolicy::default())
    }

    fn open_at_with_policy(
        path: impl Into<PathBuf>,
        now_unix_seconds: u64,
        policy: HistoryPolicy,
    ) -> Result<Self, HistoryError> {
        let path = path.into();
        validate_path(&path)?;
        policy.validate()?;
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(source) => {
                return Err(HistoryError::Io {
                    operation: "read history",
                    source,
                });
            }
        };
        if bytes.len() > policy.physical_limit() {
            return Err(HistoryError::FileTooLarge {
                actual: bytes.len(),
                maximum: policy.physical_limit(),
            });
        }
        let mut history = Self {
            path,
            policy,
            entries: VecDeque::new(),
            logical_bytes: 0,
            physical_bytes: bytes.len(),
            skipped_lines: 0,
            force_compact: !bytes.is_empty() && !bytes.ends_with(b"\n"),
        };
        let mut entries = Vec::new();
        for raw_line in bytes.split_inclusive(|byte| *byte == b'\n') {
            let mut content = raw_line.strip_suffix(b"\n").unwrap_or(raw_line);
            content = content.strip_suffix(b"\r").unwrap_or(content);
            if content.iter().all(u8::is_ascii_whitespace) {
                history.force_compact |= !raw_line.is_empty();
                continue;
            }
            match serde_json::from_slice::<HealthHistoryEntry>(content) {
                Ok(entry) => {
                    if entry.validate().is_err()
                        || entry.recorded_at_unix_seconds
                            > now_unix_seconds.saturating_add(HEALTH_HISTORY_MAX_FUTURE_SKEW_SECS)
                    {
                        history.skipped_lines += 1;
                        history.force_compact = true;
                    } else if now_unix_seconds.saturating_sub(entry.recorded_at_unix_seconds)
                        <= policy.max_age_secs
                    {
                        history.logical_bytes += raw_line.len();
                        entries.push(StoredEntry {
                            entry,
                            bytes: raw_line.len(),
                        });
                    }
                }
                Err(_) => {
                    history.skipped_lines += 1;
                    history.force_compact = true;
                }
            }
        }
        entries
            .sort_by_key(|stored| (stored.entry.recorded_at_unix_seconds, stored.entry.sequence));
        history.entries = entries.into();
        history.prune(now_unix_seconds);
        Ok(history)
    }

    pub fn append(
        &mut self,
        snapshot: &GamingHealthSnapshot,
        recorded_at_unix_seconds: u64,
    ) -> Result<HealthHistoryAppendReport, HistoryError> {
        if self
            .entries
            .back()
            .is_some_and(|stored| stored.entry.recorded_at_unix_seconds > recorded_at_unix_seconds)
        {
            return Err(HistoryError::NonMonotonicTimestamp);
        }
        let entry = HealthHistoryEntry::from_snapshot(snapshot, recorded_at_unix_seconds)?;
        let line = entry.to_line()?;
        self.entries.push_back(StoredEntry {
            entry,
            bytes: line.len(),
        });
        self.logical_bytes += line.len();
        self.prune(recorded_at_unix_seconds);
        let projected_physical = self.physical_bytes.saturating_add(line.len());
        let wasted = projected_physical.saturating_sub(self.logical_bytes);
        let compacted =
            self.force_compact || self.skipped_lines != 0 || wasted >= self.policy.compaction_slack;
        let skipped_lines = self.skipped_lines;
        let operation = if compacted {
            self.compact()
        } else {
            append_line(&self.path, &line).map(|()| self.physical_bytes = projected_physical)
        };
        if let Err(error) = operation {
            self.reload(recorded_at_unix_seconds)?;
            return Err(error);
        }
        Ok(HealthHistoryAppendReport {
            retained_entries: self.entries.len(),
            physical_bytes: self.physical_bytes,
            compacted,
            skipped_lines,
        })
    }

    pub fn summarize(
        &self,
        queried_at_unix_seconds: u64,
        target_filter: Option<&str>,
    ) -> HealthHistorySummary {
        let selected_target = match target_filter {
            Some(target) => Some(target.to_string()),
            None => self
                .entries()
                .filter(|entry| {
                    timestamp_distance(entry.recorded_at_unix_seconds, queried_at_unix_seconds)
                        <= HEALTH_HISTORY_QUERY_WINDOW_SECS
                })
                .min_by_key(|entry| {
                    timestamp_distance(entry.recorded_at_unix_seconds, queried_at_unix_seconds)
                })
                .map(|entry| entry.target.clone()),
        };
        let mut good_count = 0;
        let mut unstable_count = 0;
        let mut bad_count = 0;
        let mut unknown_count = 0;
        let mut nearest: Option<(&HealthHistoryEntry, u64)> = None;
        if let Some(target) = selected_target.as_deref() {
            for entry in self.entries().filter(|entry| entry.target == target) {
                let distance =
                    timestamp_distance(entry.recorded_at_unix_seconds, queried_at_unix_seconds);
                if distance > HEALTH_HISTORY_QUERY_WINDOW_SECS {
                    continue;
                }
                match entry.state {
                    Some(GamingHealthState::Good) => good_count += 1,
                    Some(GamingHealthState::Unstable) => unstable_count += 1,
                    Some(GamingHealthState::Bad) => bad_count += 1,
                    None => unknown_count += 1,
                }
                if nearest.is_none_or(|(_, best)| distance < best) {
                    nearest = Some((entry, distance));
                }
            }
        }
        let snapshot_count = good_count + unstable_count + bad_count + unknown_count;
        let state = if bad_count != 0 {
            Some(GamingHealthState::Bad)
        } else if unstable_count != 0 {
            Some(GamingHealthState::Unstable)
        } else if good_count != 0 {
            Some(GamingHealthState::Good)
        } else {
            None
        };
        let explanation = match state {
            Some(GamingHealthState::Bad) => "Yes: at least one explicit snapshot for this target within five minutes of the requested time was bad. This does not prove the cause or continuous coverage.",
            Some(GamingHealthState::Unstable) => "Possibly: at least one nearby explicit snapshot was unstable and none was bad. This is not continuous coverage.",
            Some(GamingHealthState::Good) => "No bad or unstable snapshot was recorded for this target within five minutes of the requested time; at least one was good. This does not prove the connection stayed good.",
            None if nearest.is_some() => "Nearby snapshots do not contain a good, unstable, or bad verdict, so history cannot say whether the connection was bad.",
            None => "No usable snapshot for this target was recorded within five minutes of the requested time; explicit probing was not continuous.",
        }
        .to_string();
        HealthHistorySummary {
            queried_at_unix_seconds,
            target: selected_target,
            state,
            explanation,
            snapshot_count,
            good_count,
            unstable_count,
            bad_count,
            unknown_count,
            nearest: nearest.map(|(entry, _)| entry.clone()),
            nearest_distance_seconds: nearest.map(|(_, distance)| distance),
            skipped_lines: self.skipped_lines,
        }
    }

    pub fn entries(&self) -> impl DoubleEndedIterator<Item = &HealthHistoryEntry> {
        self.entries.iter().map(|stored| &stored.entry)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn skipped_lines(&self) -> usize {
        self.skipped_lines
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn reload(&mut self, now_unix_seconds: u64) -> Result<(), HistoryError> {
        let reloaded = Self::open_at_with_policy(&self.path, now_unix_seconds, self.policy)?;
        *self = reloaded;
        Ok(())
    }

    fn prune(&mut self, now_unix_seconds: u64) {
        while self.entries.front().is_some_and(|stored| {
            now_unix_seconds.saturating_sub(stored.entry.recorded_at_unix_seconds)
                > self.policy.max_age_secs
        }) {
            self.pop_front();
        }
        while self.entries.len() > self.policy.max_entries {
            self.pop_front();
        }
        while self.logical_bytes > self.policy.max_bytes {
            self.pop_front();
        }
    }

    fn pop_front(&mut self) {
        if let Some(stored) = self.entries.pop_front() {
            self.logical_bytes = self.logical_bytes.saturating_sub(stored.bytes);
        }
    }

    fn compact(&mut self) -> Result<(), HistoryError> {
        let mut bytes = Vec::with_capacity(self.logical_bytes);
        let mut lengths = Vec::with_capacity(self.entries.len());
        for stored in &self.entries {
            let line = stored.entry.to_line()?;
            lengths.push(line.len());
            bytes.extend_from_slice(&line);
        }
        atomic_write(&self.path, &bytes)?;
        self.physical_bytes = bytes.len();
        self.logical_bytes = bytes.len();
        for (stored, length) in self.entries.iter_mut().zip(lengths) {
            stored.bytes = length;
        }
        self.skipped_lines = 0;
        self.force_compact = false;
        Ok(())
    }
}

#[derive(Debug)]
pub enum HistoryError {
    InvalidPath(&'static str),
    InvalidPolicy(&'static str),
    InvalidEntry(String),
    EntryTooLarge {
        actual: usize,
        maximum: usize,
    },
    FileTooLarge {
        actual: usize,
        maximum: usize,
    },
    NonMonotonicTimestamp,
    Clock(SystemTimeError),
    Json(serde_json::Error),
    Io {
        operation: &'static str,
        source: io::Error,
    },
}

impl fmt::Display for HistoryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPath(message) => write!(formatter, "invalid history path: {message}"),
            Self::InvalidPolicy(message) => write!(formatter, "invalid history policy: {message}"),
            Self::InvalidEntry(message) => write!(formatter, "invalid history entry: {message}"),
            Self::EntryTooLarge { actual, maximum } => write!(
                formatter,
                "history entry is {actual} bytes; the maximum is {maximum}"
            ),
            Self::FileTooLarge { actual, maximum } => write!(
                formatter,
                "history file is {actual} bytes; the safety limit is {maximum}. Move it aside explicitly before recording more history"
            ),
            Self::NonMonotonicTimestamp => formatter.write_str(
                "wall-clock history timestamps moved backwards; reopen history after correcting the clock",
            ),
            Self::Clock(error) => write!(formatter, "wall clock is before the Unix epoch: {error}"),
            Self::Json(error) => write!(formatter, "history JSON failed: {error}"),
            Self::Io { operation, source } => write!(formatter, "{operation} failed: {source}"),
        }
    }
}

impl Error for HistoryError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Clock(error) => Some(error),
            Self::Json(error) => Some(error),
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<SystemTimeError> for HistoryError {
    fn from(error: SystemTimeError) -> Self {
        Self::Clock(error)
    }
}

impl From<serde_json::Error> for HistoryError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

pub fn unix_time_seconds() -> Result<u64, HistoryError> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

fn timestamp_distance(left: u64, right: u64) -> u64 {
    left.abs_diff(right)
}

fn duration_millis(duration: Option<std::time::Duration>) -> Option<u64> {
    duration.map(|duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX))
}

fn validate_text(
    value: &str,
    maximum_chars: usize,
    field: &str,
    allow_empty: bool,
) -> Result<(), HistoryError> {
    if (!allow_empty && value.trim().is_empty()) || value.chars().count() > maximum_chars {
        let minimum = if allow_empty { 0 } else { 1 };
        return Err(HistoryError::InvalidEntry(format!(
            "{field} must contain {minimum}..={maximum_chars} characters"
        )));
    }
    if value.chars().any(char::is_control) {
        return Err(HistoryError::InvalidEntry(format!(
            "{field} must not contain control characters"
        )));
    }
    Ok(())
}

fn validate_path(path: &Path) -> Result<(), HistoryError> {
    let display = path.to_string_lossy();
    if path.as_os_str().is_empty() || !path.is_absolute() {
        return Err(HistoryError::InvalidPath(
            "an absolute local file path is required",
        ));
    }
    if display.contains("://")
        || display.starts_with("\\\\")
        || display.starts_with("//")
        || display.starts_with("\\\\?\\")
        || display.starts_with("\\\\.\\")
    {
        return Err(HistoryError::InvalidPath(
            "URLs, UNC paths, and device paths are not allowed",
        ));
    }
    Ok(())
}

fn append_line(path: &Path, line: &[u8]) -> Result<(), HistoryError> {
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|source| HistoryError::Io {
        operation: "open history for append",
        source,
    })?;
    file.write_all(line)
        .and_then(|()| file.sync_data())
        .map_err(|source| HistoryError::Io {
            operation: "append history",
            source,
        })
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), HistoryError> {
    let parent = path.parent().ok_or(HistoryError::InvalidPath(
        "history path must have a parent directory",
    ))?;
    let mut temporary = NamedTempFile::new_in(parent).map_err(|source| HistoryError::Io {
        operation: "create temporary history",
        source,
    })?;
    temporary
        .write_all(bytes)
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|source| HistoryError::Io {
            operation: "write temporary history",
            source,
        })?;
    temporary.persist(path).map_err(|error| HistoryError::Io {
        operation: "replace history",
        source: error.error,
    })?;
    #[cfg(unix)]
    fs::File::open(parent)
        .and_then(|directory| directory.sync_all())
        .map_err(|source| HistoryError::Io {
            operation: "sync history directory",
            source,
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tempfile::tempdir;

    use super::*;
    use crate::{ProbeTarget, HEALTH_HISTORY_MAX_AGE_SECS};

    fn snapshot(sequence: u64) -> GamingHealthSnapshot {
        GamingHealthSnapshot {
            sequence,
            observed_at: Duration::ZERO,
            target: ProbeTarget::hostname("target-a"),
            resolved_target: None,
            state: Some(GamingHealthState::Good),
            reason: "synthetic".to_string(),
            fresh: true,
            samples: 1,
            replies: 1,
            timeouts: 0,
            errors: 0,
            mean_rtt: Some(Duration::from_millis(20)),
            p95_rtt: Some(Duration::from_millis(20)),
            jitter: Some(Duration::ZERO),
            timeout_ratio: Some(0.0),
            error_ratio: Some(0.0),
            last_outcome: None,
            last_error: None,
        }
    }

    #[test]
    fn small_policy_compacts_and_enforces_entry_limits() {
        let directory = tempdir().unwrap();
        let path = directory.path().join("history.jsonl");
        let policy = HistoryPolicy {
            max_age_secs: 1_000,
            max_entries: 3,
            max_bytes: 4_096,
            compaction_slack: 256,
        };
        let mut history = HealthHistoryFile::open_at_with_policy(&path, 1_000, policy).unwrap();
        let mut compacted = false;
        for sequence in 1..=6 {
            let report = history
                .append(&snapshot(sequence), 1_000 + sequence)
                .unwrap();
            compacted |= report.compacted;
        }
        assert!(compacted);
        assert_eq!(history.len(), 3);
        assert_eq!(
            history
                .entries()
                .map(|entry| entry.sequence)
                .collect::<Vec<_>>(),
            vec![4, 5, 6]
        );
        assert!(history.physical_bytes <= policy.physical_limit());

        let reopened = HealthHistoryFile::open_at_with_policy(&path, 1_006, policy).unwrap();
        assert_eq!(
            reopened
                .entries()
                .map(|entry| entry.sequence)
                .collect::<Vec<_>>(),
            vec![4, 5, 6]
        );
    }

    #[test]
    fn small_policy_enforces_byte_and_physical_file_limits() {
        let directory = tempdir().unwrap();
        let path = directory.path().join("history.jsonl");
        let policy = HistoryPolicy {
            max_age_secs: 1_000,
            max_entries: 100,
            max_bytes: 1_024,
            compaction_slack: 512,
        };
        let mut history = HealthHistoryFile::open_at_with_policy(&path, 2_000, policy).unwrap();
        for sequence in 1..=10 {
            history
                .append(&snapshot(sequence), 2_000 + sequence)
                .unwrap();
        }
        assert!(history.logical_bytes <= policy.max_bytes);
        assert!(history.physical_bytes <= policy.physical_limit());
        let reopened = HealthHistoryFile::open_at_with_policy(&path, 2_010, policy).unwrap();
        assert!(reopened.logical_bytes <= policy.max_bytes);

        let oversized_path = directory.path().join("oversized.jsonl");
        fs::write(&oversized_path, vec![b' '; policy.physical_limit() + 1]).unwrap();
        assert!(matches!(
            HealthHistoryFile::open_at_with_policy(&oversized_path, 2_010, policy),
            Err(HistoryError::FileTooLarge { .. })
        ));
        assert!(matches!(
            HistoryPolicy {
                max_age_secs: HEALTH_HISTORY_MAX_AGE_SECS + 1,
                ..policy
            }
            .validate(),
            Err(HistoryError::InvalidPolicy(_))
        ));
    }
}
