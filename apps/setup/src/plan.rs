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
const NOTIFICATIONS_KEY: &str = "Software\\Classes\\AppUserModelId\\LyfeOS.Notifications";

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
    /// A component's Updater root. Undo removes what Setup and the Updater
    /// own in it (releases, also those added after install; staging; the
    /// pointer; the launcher) and keeps `data` and any files people added,
    /// unless they asked for the whole folder to go (`Plan::remove_data`).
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
    /// The `.ico` file of this component, drawn by `design-tokens`.
    Logo(String),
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
    /// What the user sees: component name or feature label.
    pub display: String,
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
    /// Uninstall only: also delete each app folder with everything in it
    /// (`data` and files people put there). Off by default; preview what
    /// that deletes with [`crate::Setup::kept_files`].
    pub remove_data: bool,
    /// Bytes the install writes (payload files and pointers).
    pub bytes: u64,
}

/// Sizes as people read them: "812 KB", "4.2 MB".
pub fn human_size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 30 => format!("{:.1} GB", b as f64 / (1u64 << 30) as f64),
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
        b => format!("{} KB", b.div_ceil(1024)),
    }
}

impl Plan {
    /// One plain-language line per step, for the review screen.
    pub fn describe(&self) -> Vec<String> {
        self.units
            .iter()
            .map(|u| {
                let feature = u.name.contains('.');
                let (mut files, mut size, mut shortcut) = (0, 0, false);
                for a in &u.actions {
                    match a {
                        Action::WriteFile { size: s, .. } => {
                            files += 1;
                            size += s;
                        }
                        Action::Shortcut { .. } => shortcut = true,
                        _ => {}
                    }
                }
                match (u.op, feature) {
                    (Op::Install, false) => format!(
                        "Install {} {} ({}, {files} files{})",
                        u.display,
                        u.version,
                        human_size(size),
                        if shortcut {
                            ", Start menu shortcut"
                        } else {
                            ""
                        }
                    ),
                    (Op::Install, true) => format!("Turn on: {}", u.display),
                    (Op::Remove, false) if self.remove_data => {
                        format!(
                            "Remove {} {} and delete its folder with everything in it",
                            u.display, u.version
                        )
                    }
                    (Op::Remove, false) => {
                        format!(
                            "Remove {} {} (your data and files you added are kept)",
                            u.display, u.version
                        )
                    }
                    (Op::Remove, true) => format!("Turn off: {}", u.display),
                }
            })
            .collect()
    }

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
        // Also the `Programs` folders above ours, which Setup may have to create.
        Action::CreateDir { path } => {
            inside(path)
                || Some(path.as_path()) == paths.root.parent()
                || Some(path.as_path()) == paths.start_menu.parent()
        }
        Action::AppRoot { path } | Action::WriteFile { path, .. } => inside(path),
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

/// The Apps & Features entry and the identity every app's toasts are sent
/// under (`notifications_core::windows::DEFAULT_AUMID`), owned by the Setup
/// component. Windows drops toasts from an unregistered identity.
pub(crate) fn uninstall_entry(paths: &Paths, version: &str, setup_exe: &Path) -> Vec<Action> {
    let exe = setup_exe.display();
    vec![
        sz(NOTIFICATIONS_KEY, "DisplayName", "LyfeOS"),
        sz(UNINSTALL_KEY, "DisplayName", "LyfeOS"),
        sz(UNINSTALL_KEY, "DisplayVersion", version),
        sz(UNINSTALL_KEY, "Publisher", "LyfeOS"),
        sz(
            UNINSTALL_KEY,
            "InstallLocation",
            paths.root.display().to_string(),
        ),
        sz(
            UNINSTALL_KEY,
            "DisplayIcon",
            setup_exe
                .with_file_name(crate::LOGO_FILE)
                .display()
                .to_string(),
        ),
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
