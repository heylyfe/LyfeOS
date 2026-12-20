use crate::catalogue::{Component, Feature, FeatureKind};
use crate::error::SetupError;
use crate::host::RegValue;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Component as PathPart, Path, PathBuf};

pub(crate) const UNINSTALL_KEY: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\LyfeOS";
pub(crate) const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const CLASSES: &str = "Software\\Classes\\";

/// Where Setup may write. Nothing outside these two folders is ever touched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paths {
    /// `%LOCALAPPDATA%\Programs\LyfeOS`
    pub root: PathBuf,
    /// `%APPDATA%\Microsoft\Windows\Start Menu\Programs\LyfeOS`
    pub start_menu: PathBuf,
}

impl Paths {
    pub fn for_current_user() -> Option<Self> {
        // Plans and journals are JSON, so the paths must be valid Unicode.
        let local = std::env::var("LOCALAPPDATA").ok()?;
        let roaming = std::env::var("APPDATA").ok()?;
        Some(Self {
            root: Path::new(&local).join("Programs").join("LyfeOS"),
            start_menu: Path::new(&roaming)
                .join("Microsoft\\Windows\\Start Menu\\Programs")
                .join("LyfeOS"),
        })
    }

    /// The Updater `Layout` root of one component.
    pub fn app_root(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    pub(crate) fn journals(&self) -> PathBuf {
        self.root.join(".setup").join("journals")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    CreateDir {
        path: PathBuf,
    },
    /// A component's Updater root. Undo removes everything in it except
    /// `data` (unless the user asked to remove their data), including
    /// releases the Updater added after install.
    AppRoot {
        path: PathBuf,
    },
    WriteFile {
        path: PathBuf,
        source: Source,
        size: u64,
        sha256: String,
    },
    SetRegistry {
        key: String,
        name: String,
        value: RegValue,
    },
    Shortcut {
        path: PathBuf,
        target: PathBuf,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Bundle(PathBuf),
    Text(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Install,
    Remove,
}

/// One journalled step: a component (`explorer`) or one of its shell
/// features (`explorer.context-menu`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unit {
    pub name: String,
    pub op: Op,
    pub version: String,
    /// Install: what will be done, in order. Remove: what was recorded at
    /// install; it is undone in reverse.
    pub actions: Vec<Action>,
    /// The component's main executable once installed.
    pub entry: Option<PathBuf>,
    /// Units that must already be installed (or be installed earlier in the
    /// same plan) when this one is applied.
    #[serde(default)]
    pub requires: Vec<String>,
}

/// The full dry run shown to the user. Nothing is written until
/// [`crate::Setup::apply`] gets this plan with its own [`Plan::hash`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub units: Vec<Unit>,
    pub remove_data: bool,
    /// Bytes the install writes (payload files and pointers).
    pub bytes: u64,
}

impl Plan {
    /// SHA-256 of the canonical JSON of the whole plan. The confirmation.
    pub fn hash(&self) -> String {
        let bytes = serde_json::to_vec(self).expect("plan serialises");
        hex::encode(Sha256::digest(bytes))
    }
}

/// Refuses anything outside the per-user area and the HKCU allow-list.
pub(crate) fn check_action(paths: &Paths, action: &Action) -> Result<(), SetupError> {
    let inside = |p: &Path| {
        (p.starts_with(&paths.root) || p.starts_with(&paths.start_menu))
            && !p.components().any(|c| matches!(c, PathPart::ParentDir))
    };
    let ok = match action {
        Action::CreateDir { path } | Action::AppRoot { path } | Action::WriteFile { path, .. } => {
            inside(path)
        }
        Action::Shortcut { path, target } => {
            path.starts_with(&paths.start_menu) && inside(path) && inside(target)
        }
        Action::SetRegistry { key, .. } => {
            key == UNINSTALL_KEY
                || key == RUN_KEY
                || (key.starts_with(CLASSES) && !key.split('\\').any(|p| p.is_empty() || p == ".."))
        }
    };
    if ok {
        Ok(())
    } else {
        Err(SetupError::Unsafe(format!("{action:?}")))
    }
}

fn sz(key: &str, name: &str, value: impl Into<String>) -> Action {
    Action::SetRegistry {
        key: key.to_owned(),
        name: name.to_owned(),
        value: RegValue::Sz(value.into()),
    }
}

/// HKCU registry values for one shell-integration feature.
pub(crate) fn feature_actions(component: &Component, feature: &Feature, exe: &Path) -> Vec<Action> {
    let exe = exe.display().to_string();
    let verb = format!("LyfeOS.{}.{}", component.id, feature.id);
    match &feature.kind {
        FeatureKind::ContextMenu { targets } => targets
            .iter()
            .flat_map(|target| {
                let key = format!("{CLASSES}{target}\\shell\\{verb}");
                let arg = if target == "Directory\\Background" {
                    "%V"
                } else {
                    "%1"
                };
                [
                    sz(&key, "", feature.label.clone()),
                    sz(&key, "Icon", exe.clone()),
                    sz(
                        &format!("{key}\\command"),
                        "",
                        format!("\"{exe}\" \"{arg}\""),
                    ),
                ]
            })
            .collect(),
        FeatureKind::OpenWith { extensions } => {
            let prog_id = format!("LyfeOS.{}", component.id);
            let key = format!("{CLASSES}{prog_id}");
            let mut actions = vec![
                sz(&key, "", component.name.clone()),
                sz(
                    &format!("{key}\\shell\\open\\command"),
                    "",
                    format!("\"{exe}\" \"%1\""),
                ),
            ];
            for ext in extensions {
                actions.push(sz(
                    &format!("{CLASSES}{ext}\\OpenWithProgids"),
                    &prog_id,
                    "",
                ));
            }
            actions
        }
        FeatureKind::Startup => vec![sz(RUN_KEY, &verb, format!("\"{exe}\""))],
    }
}

/// The Apps & Features entry, owned by the Setup component.
pub(crate) fn uninstall_entry(paths: &Paths, version: &str, setup_exe: &Path) -> Vec<Action> {
    let exe = setup_exe.display();
    vec![
        sz(UNINSTALL_KEY, "DisplayName", "LyfeOS"),
        sz(UNINSTALL_KEY, "DisplayVersion", version),
        sz(UNINSTALL_KEY, "Publisher", "LyfeOS"),
        sz(
            UNINSTALL_KEY,
            "InstallLocation",
            paths.root.display().to_string(),
        ),
        sz(UNINSTALL_KEY, "DisplayIcon", exe.to_string()),
        sz(
            UNINSTALL_KEY,
            "UninstallString",
            format!("\"{exe}\" uninstall"),
        ),
        sz(UNINSTALL_KEY, "ModifyPath", format!("\"{exe}\" modify")),
        Action::SetRegistry {
            key: UNINSTALL_KEY.to_owned(),
            name: "NoRepair".to_owned(),
            value: RegValue::Dword(1),
        },
    ]
}
