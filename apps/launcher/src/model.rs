use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    WindowsApp,
    LyfeOsApp,
    File,
    Folder,
    Workspace,
    Jarvis,
    CalendarEvent,
    Alarm,
}

impl ItemKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::WindowsApp => "App",
            Self::LyfeOsApp => "LyfeOS app",
            Self::File => "File",
            Self::Folder => "Folder",
            Self::Workspace => "Workspaces",
            Self::Jarvis => "JARVIS",
            Self::CalendarEvent => "Event",
            Self::Alarm => "Alarm",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchTarget {
    OpenPath(PathBuf),
}

impl LaunchTarget {
    pub fn path(&self) -> &Path {
        match self {
            Self::OpenPath(path) => path,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub kind: ItemKind,
    pub target: LaunchTarget,
    #[serde(default)]
    pub keywords: Vec<String>,
}

impl Item {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        subtitle: impl Into<String>,
        kind: ItemKind,
        path: PathBuf,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: subtitle.into(),
            kind,
            target: LaunchTarget::OpenPath(path),
            keywords: Vec::new(),
        }
    }

    pub fn with_keywords(mut self, keywords: Vec<String>) -> Self {
        self.keywords = keywords;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RankedItem {
    pub item: Item,
    pub score: i64,
}

impl RankedItem {
    pub fn new(item: Item, score: i64) -> Self {
        Self { item, score }
    }
}
