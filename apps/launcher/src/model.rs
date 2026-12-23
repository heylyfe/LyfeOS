use crate::desktop::WindowAction;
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
    Calculator,
    Timer,
    Note,
    Screenshot,
    CalendarEvent,
    Alarm,
    Window,
    Sound,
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
            Self::Calculator => "Calculator",
            Self::Timer => "Timer",
            Self::Note => "Sticky note",
            Self::Screenshot => "Screenshot",
            Self::CalendarEvent => "Event",
            Self::Alarm => "Alarm",
            Self::Window => "Open window",
            Self::Sound => "Sound",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchTarget {
    OpenPath(PathBuf),
    Inline,
    Timer {
        label: String,
        duration_ms: u64,
    },
    Note {
        title: String,
        text: String,
    },
    Event {
        text: String,
    },
    Window {
        id: isize,
        action: WindowAction,
    },
    Mute {
        app: String,
        muted: bool,
    },
    /// A setup of the Workspaces app, by name.
    OpenSetup(String),
    AskJarvis(String),
    JarvisConfirm {
        id: String,
        approve: bool,
    },
}

impl LaunchTarget {
    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::OpenPath(path) => Some(path),
            _ => None,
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

    pub fn inline(
        id: impl Into<String>,
        title: impl Into<String>,
        subtitle: impl Into<String>,
        kind: ItemKind,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: subtitle.into(),
            kind,
            target: LaunchTarget::Inline,
            keywords: Vec::new(),
        }
    }

    pub fn with_keywords(mut self, keywords: Vec<String>) -> Self {
        self.keywords = keywords;
        self
    }

    pub fn with_target(mut self, target: LaunchTarget) -> Self {
        self.target = target;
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
