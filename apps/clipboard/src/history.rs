use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeSet;
use std::error::Error;
use std::fmt::{Debug, Display, Formatter};
use zeroize::{Zeroize, Zeroizing};

use crate::content::{ClipboardContent, ContentError};
use crate::search::matches_query;
use crate::sensitivity;

pub use clipboard_config::{normalize_app_name, HistoryConfig};

#[derive(Serialize)]
pub struct ClipboardEntry {
    pub id: u64,
    pub content: ClipboardContent,
    pub source_app: Option<String>,
    pub captured_at_unix_ms: u64,
}

#[derive(Deserialize)]
struct ClipboardEntryRepr {
    id: u64,
    #[serde(default)]
    content: Option<ClipboardContent>,
    #[serde(default)]
    text: Option<String>,
    source_app: Option<String>,
    captured_at_unix_ms: u64,
}

impl<'de> Deserialize<'de> for ClipboardEntry {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let repr = ClipboardEntryRepr::deserialize(deserializer)?;
        let content = repr
            .content
            .or_else(|| repr.text.map(ClipboardContent::Text))
            .ok_or_else(|| serde::de::Error::missing_field("content"))?;
        Ok(Self {
            id: repr.id,
            content,
            source_app: repr.source_app,
            captured_at_unix_ms: repr.captured_at_unix_ms,
        })
    }
}

impl ClipboardEntry {
    pub fn len(&self) -> usize {
        self.content.byte_len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn text(&self) -> Option<&str> {
        match &self.content {
            ClipboardContent::Text(text) => Some(text),
            ClipboardContent::RichText(rich) => Some(&rich.plain_text),
            _ => None,
        }
    }
}

impl Debug for ClipboardEntry {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ClipboardEntry")
            .field("id", &self.id)
            .field("content_kind", &self.content.kind())
            .field("source_app", &self.source_app)
            .field("captured_at_unix_ms", &self.captured_at_unix_ms)
            .field("decoded_bytes", &self.len())
            .finish_non_exhaustive()
    }
}

impl Drop for ClipboardEntry {
    fn drop(&mut self) {
        if let Some(source_app) = &mut self.source_app {
            source_app.zeroize();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SensitiveKind {
    PasswordManagerFormat,
    PrivateKey,
    CredentialAssignment,
    TokenLikeString,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExclusionReason {
    Empty,
    TooLarge { limit: usize },
    ContentTooLarge(&'static str),
    ExcludedApplication,
    Sensitive(SensitiveKind),
}

impl Display for ExclusionReason {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(formatter, "empty clipboard content"),
            Self::TooLarge { limit } => {
                write!(formatter, "clipboard content exceeds {limit} bytes")
            }
            Self::ContentTooLarge(kind) => write!(formatter, "{kind} exceeds its size limit"),
            Self::ExcludedApplication => write!(formatter, "source application is excluded"),
            Self::Sensitive(SensitiveKind::PasswordManagerFormat) => {
                write!(formatter, "password-manager export detected")
            }
            Self::Sensitive(SensitiveKind::PrivateKey) => write!(formatter, "private key detected"),
            Self::Sensitive(SensitiveKind::CredentialAssignment) => {
                write!(formatter, "credential assignment detected")
            }
            Self::Sensitive(SensitiveKind::TokenLikeString) => {
                write!(formatter, "token-like string detected")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureOutcome {
    Captured(u64),
    Duplicate(u64),
    Excluded(ExclusionReason),
}

#[derive(Debug)]
pub enum HistoryError {
    InvalidConfig(String),
    InvalidData(String),
    InvalidContent(ContentError),
    IdExhausted,
}

impl Display for HistoryError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidConfig(message) => {
                write!(formatter, "invalid history configuration: {message}")
            }
            Self::InvalidData(message) => write!(formatter, "invalid history data: {message}"),
            Self::InvalidContent(source) => {
                write!(formatter, "invalid clipboard content: {source}")
            }
            Self::IdExhausted => write!(formatter, "clipboard entry identifiers are exhausted"),
        }
    }
}

impl Error for HistoryError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidContent(source) => Some(source),
            _ => None,
        }
    }
}

impl From<ContentError> for HistoryError {
    fn from(error: ContentError) -> Self {
        Self::InvalidContent(error)
    }
}

impl From<clipboard_config::ConfigError> for HistoryError {
    fn from(error: clipboard_config::ConfigError) -> Self {
        Self::InvalidConfig(error.message)
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    format_version: u32,
    entries: Vec<ClipboardEntry>,
    next_id: u64,
    config: HistoryConfig,
}

impl Default for History {
    fn default() -> Self {
        Self {
            format_version: 1,
            entries: Vec::new(),
            next_id: 1,
            config: HistoryConfig::default(),
        }
    }
}

impl History {
    pub fn new(config: HistoryConfig) -> Result<Self, HistoryError> {
        config.validate()?;
        Ok(Self {
            format_version: 1,
            entries: Vec::new(),
            next_id: 1,
            config,
        })
    }

    pub fn validate(&self) -> Result<(), HistoryError> {
        self.config.validate()?;
        if self.format_version != 1 {
            return Err(HistoryError::InvalidData(format!(
                "unsupported format version {}",
                self.format_version
            )));
        }
        if self.next_id == 0 {
            return Err(HistoryError::InvalidData(
                "next_id must be greater than zero".to_string(),
            ));
        }
        let mut identifiers = BTreeSet::new();
        for entry in &self.entries {
            if entry.id == 0 || !identifiers.insert(entry.id) {
                return Err(HistoryError::InvalidData(
                    "entry identifiers must be unique and non-zero".to_string(),
                ));
            }
            if entry.id >= self.next_id {
                return Err(HistoryError::InvalidData(
                    "next_id must exceed every entry identifier".to_string(),
                ));
            }
            entry.content.validate()?;
        }
        Ok(())
    }

    pub fn config(&self) -> &HistoryConfig {
        &self.config
    }

    pub fn entries(&self) -> &[ClipboardEntry] {
        &self.entries
    }

    pub fn entry(&self, id: u64) -> Option<&ClipboardEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn capture(
        &mut self,
        text: String,
        source_app: Option<&str>,
        now_unix_ms: u64,
    ) -> Result<CaptureOutcome, HistoryError> {
        self.capture_content(ClipboardContent::Text(text), source_app, now_unix_ms)
    }

    pub fn capture_content(
        &mut self,
        content: ClipboardContent,
        source_app: Option<&str>,
        now_unix_ms: u64,
    ) -> Result<CaptureOutcome, HistoryError> {
        let mut content = Zeroizing::new(content);
        self.config.validate()?;
        if let Err(error) = content.validate() {
            return match error {
                ContentError::Empty => Ok(CaptureOutcome::Excluded(ExclusionReason::Empty)),
                ContentError::TooLarge(kind) => Ok(CaptureOutcome::Excluded(
                    ExclusionReason::ContentTooLarge(kind),
                )),
                other => Err(other.into()),
            };
        }
        if content.byte_len() > self.config.max_entry_bytes {
            return Ok(CaptureOutcome::Excluded(ExclusionReason::TooLarge {
                limit: self.config.max_entry_bytes,
            }));
        }
        if self.config.excludes_app(source_app) {
            return Ok(CaptureOutcome::Excluded(
                ExclusionReason::ExcludedApplication,
            ));
        }
        if self.config.sensitive_filter {
            let searchable = Zeroizing::new(content.searchable_text());
            if let Some(kind) = sensitivity::classify(&searchable) {
                return Ok(CaptureOutcome::Excluded(ExclusionReason::Sensitive(kind)));
            }
        }

        self.prune_expired(now_unix_ms);
        if let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.content.eq(&*content))
        {
            // Copied again: it is the newest copy now, not the old one.
            let mut existing = self.entries.remove(index);
            existing.captured_at_unix_ms = now_unix_ms.max(existing.captured_at_unix_ms);
            let id = existing.id;
            self.entries.insert(0, existing);
            return Ok(CaptureOutcome::Duplicate(id));
        }

        let id = self.next_id;
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or(HistoryError::IdExhausted)?;
        self.entries.insert(
            0,
            ClipboardEntry {
                id,
                content: std::mem::take(&mut *content),
                source_app: source_app.map(str::to_string),
                captured_at_unix_ms: now_unix_ms,
            },
        );
        self.enforce_limits();
        Ok(CaptureOutcome::Captured(id))
    }

    pub fn apply_retention(&mut self, now_unix_ms: u64) -> usize {
        self.prune_expired(now_unix_ms) + self.enforce_limits()
    }

    pub fn prune_expired(&mut self, now_unix_ms: u64) -> usize {
        let Some(max_age_seconds) = self.config.max_age_seconds else {
            return 0;
        };
        let max_age_ms = max_age_seconds.saturating_mul(1000);
        let previous_len = self.entries.len();
        self.entries
            .retain(|entry| now_unix_ms.saturating_sub(entry.captured_at_unix_ms) <= max_age_ms);
        previous_len - self.entries.len()
    }

    /// Removes one entry. `false` when it is already gone.
    pub fn remove(&mut self, id: u64) -> bool {
        let previous_len = self.entries.len();
        self.entries.retain(|entry| entry.id != id);
        previous_len != self.entries.len()
    }

    pub fn clear(&mut self) -> usize {
        let removed = self.entries.len();
        self.entries.clear();
        removed
    }

    pub fn exclude_app(&mut self, app: &str) -> Result<(), HistoryError> {
        let normalized = normalize_app_name(app);
        if normalized.is_empty() {
            return Err(HistoryError::InvalidConfig(
                "excluded app name must not be empty".to_string(),
            ));
        }
        self.config.excluded_apps.insert(normalized);
        Ok(())
    }

    pub fn allow_app(&mut self, app: &str) -> bool {
        let normalized = normalize_app_name(app);
        self.config.excluded_apps.remove(&normalized)
    }

    pub fn search(&self, query: &str) -> Vec<u64> {
        self.entries
            .iter()
            .filter(|entry| {
                let content = entry.content.searchable_text();
                matches_query(query, &[&content])
            })
            .map(|entry| entry.id)
            .collect()
    }

    fn enforce_limits(&mut self) -> usize {
        let previous_len = self.entries.len();
        while self.entries.len() > self.config.max_entries {
            self.entries.pop();
        }
        let mut total_bytes = self
            .entries
            .iter()
            .fold(0_usize, |total, entry| total.saturating_add(entry.len()));
        while total_bytes > self.config.max_total_bytes {
            let Some(entry) = self.entries.pop() else {
                break;
            };
            total_bytes = total_bytes.saturating_sub(entry.len());
        }
        previous_len - self.entries.len()
    }
}
