//! Typed search model shared by the UI, tests and future integrations.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::PathBuf;

/// Where a result came from. Kept deliberately small and stable: a future
/// assistant integration can match on it without depending on UI code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Source {
    /// An installed application, Start Menu shortcut or PATH executable.
    App,
    /// A Windows Settings page or Control Panel applet.
    Setting,
    /// A file on disk.
    File,
    /// A directory on disk.
    Folder,
    /// A recent search query (empty-query view only).
    Search,
}

impl Source {
    pub const ALL: [Source; 5] = [
        Source::App,
        Source::Setting,
        Source::File,
        Source::Folder,
        Source::Search,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Source::App => "App",
            Source::Setting => "Setting",
            Source::File => "File",
            Source::Folder => "Folder",
            Source::Search => "Search",
        }
    }

    /// Short uppercase badge used by the UI.
    pub fn badge(self) -> &'static str {
        match self {
            Source::App => "APP",
            Source::Setting => "SET",
            Source::File => "FILE",
            Source::Folder => "DIR",
            Source::Search => "GO",
        }
    }

    pub fn is_file_like(self) -> bool {
        matches!(self, Source::File | Source::Folder)
    }
}

/// What activating a result does. The UI executes it; the core never launches
/// anything itself, which keeps tests and future callers in control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Open with the shell (files, folders, shortcuts, executables).
    OpenPath(PathBuf),
    /// Open a URI such as `ms-settings:display`.
    OpenUri(String),
    /// Put this text in the search box and search again (recent searches).
    SetQuery(String),
}

impl Action {
    pub fn target(&self) -> String {
        match self {
            Action::OpenPath(path) => path.display().to_string(),
            Action::OpenUri(uri) => uri.clone(),
            Action::SetQuery(query) => query.clone(),
        }
    }
}

/// One searchable entry before ranking.
#[derive(Clone, Debug)]
pub struct SearchItem {
    /// Stable identity, e.g. `app:c:\...\chrome.lnk` or `setting:display`.
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub source: Source,
    pub action: Action,
    /// Filesystem location when one exists (used for reveal/copy actions).
    pub path: Option<PathBuf>,
    /// Extra terms that should match, e.g. settings aliases.
    pub keywords: Vec<String>,
}

impl SearchItem {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        subtitle: impl Into<String>,
        source: Source,
        action: Action,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: subtitle.into(),
            source,
            action,
            path: None,
            keywords: Vec::new(),
        }
    }

    pub fn with_path(mut self, path: Option<PathBuf>) -> Self {
        self.path = path;
        self
    }

    pub fn with_keywords(mut self, keywords: Vec<String>) -> Self {
        self.keywords = keywords;
        self
    }
}

/// A ranked item plus the matched character ranges for highlighting.
#[derive(Clone, Debug)]
pub struct SearchHit {
    pub item: SearchItem,
    pub score: i64,
    /// Sorted, merged character ranges into `item.title`.
    pub ranges: Vec<Range<u32>>,
}

impl SearchHit {
    pub fn source(&self) -> Source {
        self.item.source
    }

    pub fn title(&self) -> &str {
        &self.item.title
    }
}

/// One file/folder result from an index or a scanner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileHit {
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    /// Last write time as Unix seconds when known.
    pub modified: Option<u64>,
}

/// A source filter. `ALL` is the default; the UI also offers per-kind chips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceMask(u8);

impl SourceMask {
    const APP: u8 = 1 << 0;
    const SETTING: u8 = 1 << 1;
    const FILE: u8 = 1 << 2;
    const SEARCH: u8 = 1 << 3;

    pub const ALL: SourceMask = SourceMask(Self::APP | Self::SETTING | Self::FILE | Self::SEARCH);
    pub const NONE: SourceMask = SourceMask(0);
    pub const APPS: SourceMask = SourceMask(Self::APP);
    pub const SETTINGS: SourceMask = SourceMask(Self::SETTING);
    pub const FILES: SourceMask = SourceMask(Self::FILE);

    fn bit(self, source: Source) -> u8 {
        match source {
            Source::App => Self::APP,
            Source::Setting => Self::SETTING,
            Source::File | Source::Folder => Self::FILE,
            Source::Search => Self::SEARCH,
        }
    }

    pub fn contains(self, source: Source) -> bool {
        self.0 & self.bit(source) != 0
    }

    pub fn with(self, source: Source) -> Self {
        SourceMask(self.0 | self.bit(source))
    }

    pub fn without(self, source: Source) -> Self {
        SourceMask(self.0 & !self.bit(source))
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn toggle(self, source: Source) -> Self {
        if self.contains(source) {
            self.without(source)
        } else {
            self.with(source)
        }
    }
}

/// A single, immutable request. Providers never see UI state.
#[derive(Clone, Debug)]
pub struct SearchRequest {
    pub query: String,
    pub limit: usize,
    pub sources: SourceMask,
}

impl SearchRequest {
    pub fn new(query: impl Into<String>) -> Self {
        Self {
            query: query.into(),
            limit: 40,
            sources: SourceMask::ALL,
        }
    }

    pub fn with_limit(mut self, limit: usize) -> Self {
        self.limit = limit.max(1);
        self
    }

    pub fn with_sources(mut self, sources: SourceMask) -> Self {
        self.sources = sources;
        self
    }
}

/// Provider status shown in the UI footer and returned by the core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderStatus {
    /// Turned off by configuration.
    Disabled,
    /// The optional index is not running/installed.
    Unavailable,
    /// Nothing requested yet.
    Idle,
    /// Work is in progress.
    Scanning,
    /// Returned what it could before a budget expired.
    Partial,
    /// Finished normally.
    Ready,
    /// The provider failed; see logs.
    Error,
}

impl ProviderStatus {
    pub fn label(self) -> &'static str {
        match self {
            ProviderStatus::Disabled => "off",
            ProviderStatus::Unavailable => "no index",
            ProviderStatus::Idle => "idle",
            ProviderStatus::Scanning => "searching",
            ProviderStatus::Partial => "partial",
            ProviderStatus::Ready => "ready",
            ProviderStatus::Error => "error",
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            ProviderStatus::Disabled
                | ProviderStatus::Unavailable
                | ProviderStatus::Partial
                | ProviderStatus::Ready
                | ProviderStatus::Error
        )
    }
}

/// Human-readable byte size (base 1024, one decimal above bytes).
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Convenience counters used by the UI and by benchmark output.
#[derive(Clone, Debug, Default)]
pub struct SourceCounts {
    pub counts: BTreeMap<Source, usize>,
}

impl SourceCounts {
    pub fn from_hits(hits: &[SearchHit]) -> Self {
        let mut counts = BTreeMap::new();
        for hit in hits {
            *counts.entry(hit.source()).or_insert(0usize) += 1;
        }
        Self { counts }
    }

    pub fn get(&self, source: Source) -> usize {
        self.counts.get(&source).copied().unwrap_or(0)
    }

    pub fn total(&self) -> usize {
        self.counts.values().sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_mask_filters_file_like_sources() {
        let mask = SourceMask::FILES;
        assert!(mask.contains(Source::File));
        assert!(mask.contains(Source::Folder));
        assert!(!mask.contains(Source::App));
        assert!(SourceMask::ALL.contains(Source::Setting));
        assert!(SourceMask::NONE.is_empty());
    }

    #[test]
    fn source_mask_toggle_round_trips() {
        let mask = SourceMask::ALL.toggle(Source::App);
        assert!(!mask.contains(Source::App));
        assert_eq!(mask.toggle(Source::App), SourceMask::ALL);
    }

    #[test]
    fn request_clamps_limit() {
        assert_eq!(SearchRequest::new("x").with_limit(0).limit, 1);
        assert_eq!(SearchRequest::new("x").with_limit(7).limit, 7);
    }

    #[test]
    fn status_terminal_set_is_stable() {
        assert!(ProviderStatus::Ready.is_terminal());
        assert!(!ProviderStatus::Scanning.is_terminal());
    }
}
