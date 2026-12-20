use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::error::Error;
use std::fmt::{Debug, Display, Formatter};
use zeroize::{Zeroize, Zeroizing};

use crate::sensitivity;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryConfig {
    pub max_entries: usize,
    pub max_entry_bytes: usize,
    pub max_total_bytes: usize,
    pub max_age_seconds: Option<u64>,
    pub sensitive_filter: bool,
    pub excluded_apps: BTreeSet<String>,
}

impl Default for HistoryConfig {
    fn default() -> Self {
        Self {
            max_entries: 100,
            max_entry_bytes: 64 * 1024,
            max_total_bytes: 1024 * 1024,
            max_age_seconds: Some(30 * 24 * 60 * 60),
            sensitive_filter: true,
            excluded_apps: default_excluded_apps(),
        }
    }
}

impl HistoryConfig {
    pub fn validate(&self) -> Result<(), HistoryError> {
        if self.max_entries == 0 {
            return Err(HistoryError::InvalidConfig(
                "max_entries must be greater than zero".to_string(),
            ));
        }
        if self.max_entry_bytes == 0 {
            return Err(HistoryError::InvalidConfig(
                "max_entry_bytes must be greater than zero".to_string(),
            ));
        }
        if self.max_total_bytes == 0 {
            return Err(HistoryError::InvalidConfig(
                "max_total_bytes must be greater than zero".to_string(),
            ));
        }
        if self
            .excluded_apps
            .iter()
            .any(|app| normalize_app_name(app).is_empty())
        {
            return Err(HistoryError::InvalidConfig(
                "excluded app names must not be empty".to_string(),
            ));
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
pub struct ClipboardEntry {
    pub id: u64,
    pub text: String,
    pub source_app: Option<String>,
    pub captured_at_unix_ms: u64,
}

impl ClipboardEntry {
    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

impl Debug for ClipboardEntry {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ClipboardEntry")
            .field("id", &self.id)
            .field("source_app", &self.source_app)
            .field("captured_at_unix_ms", &self.captured_at_unix_ms)
            .field("text_bytes", &self.text.len())
            .finish_non_exhaustive()
    }
}

impl Drop for ClipboardEntry {
    fn drop(&mut self) {
        self.text.zeroize();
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
    ExcludedApplication,
    Sensitive(SensitiveKind),
}

impl Display for ExclusionReason {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(formatter, "empty clipboard text"),
            Self::TooLarge { limit } => write!(formatter, "clipboard text exceeds {limit} bytes"),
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
    IdExhausted,
}

impl Display for HistoryError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidConfig(message) => {
                write!(formatter, "invalid history configuration: {message}")
            }
            Self::InvalidData(message) => write!(formatter, "invalid history data: {message}"),
            Self::IdExhausted => write!(formatter, "clipboard entry identifiers are exhausted"),
        }
    }
}

impl Error for HistoryError {}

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
        }
        Ok(())
    }

    pub fn config(&self) -> &HistoryConfig {
        &self.config
    }

    pub fn entries(&self) -> &[ClipboardEntry] {
        &self.entries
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
        let mut text = Zeroizing::new(text);
        self.config.validate()?;
        if text.trim().is_empty() {
            return Ok(CaptureOutcome::Excluded(ExclusionReason::Empty));
        }
        let size_limit = self.config.max_entry_bytes.min(self.config.max_total_bytes);
        if text.len() > size_limit {
            return Ok(CaptureOutcome::Excluded(ExclusionReason::TooLarge {
                limit: size_limit,
            }));
        }
        if source_app
            .map(normalize_app_name)
            .map(|app| {
                self.config
                    .excluded_apps
                    .iter()
                    .any(|excluded| normalize_app_name(excluded) == app)
            })
            .unwrap_or(false)
        {
            return Ok(CaptureOutcome::Excluded(
                ExclusionReason::ExcludedApplication,
            ));
        }
        if self.config.sensitive_filter {
            if let Some(kind) = sensitivity::classify(&text) {
                return Ok(CaptureOutcome::Excluded(ExclusionReason::Sensitive(kind)));
            }
        }

        self.prune_expired(now_unix_ms);
        if let Some(existing) = self
            .entries
            .iter()
            .find(|entry| entry.text.as_str() == text.as_str())
        {
            return Ok(CaptureOutcome::Duplicate(existing.id));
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
                text: std::mem::take(&mut *text),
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

    fn enforce_limits(&mut self) -> usize {
        let previous_len = self.entries.len();
        while self.entries.len() > self.config.max_entries {
            self.entries.pop();
        }
        let mut total_bytes = self.entries.iter().fold(0_usize, |total, entry| {
            total.saturating_add(entry.text.len())
        });
        while total_bytes > self.config.max_total_bytes {
            let Some(entry) = self.entries.pop() else {
                break;
            };
            total_bytes = total_bytes.saturating_sub(entry.text.len());
        }
        previous_len - self.entries.len()
    }
}

pub fn normalize_app_name(app: &str) -> String {
    let name = app
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(app)
        .trim()
        .to_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_string()
}

fn default_excluded_apps() -> BTreeSet<String> {
    [
        "1password",
        "bitwarden",
        "dashlane",
        "enpass",
        "keeperpasswordmanager",
        "keepass",
        "keepassxc",
        "lastpass",
        "nordpass",
        "passwordsafe",
        "proton pass",
        "protonpass",
        "pwsafe",
        "roboform",
        "zohovault",
    ]
    .iter()
    .map(|app| (*app).to_string())
    .collect()
}
