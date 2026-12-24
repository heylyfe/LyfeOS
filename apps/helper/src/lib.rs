//! What the tray helper opens, with which hotkey, and where those apps are.

use hotkeys::{Keys, Saved, Shortcut};
use settings::{
    register_providers, MemoryPersistence, PerUserConfigBackend, Registry, SettingValue,
    SettingsStore, HELPER_RECORD_CLIPBOARD,
};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    ControlCentre,
    Screenshot,
    CopyText,
    Clipboard,
    Launcher,
    Park,
    Parked,
    Terminal,
    Search,
}

impl Action {
    pub const ALL: [Self; 9] = [
        Self::ControlCentre,
        Self::Screenshot,
        Self::CopyText,
        Self::Clipboard,
        Self::Launcher,
        Self::Park,
        Self::Parked,
        Self::Terminal,
        Self::Search,
    ];

    pub fn shortcut(self) -> Shortcut {
        match self {
            Self::ControlCentre => Shortcut::ControlCentre,
            Self::Screenshot => Shortcut::Screenshot,
            Self::CopyText => Shortcut::CopyText,
            Self::Clipboard => Shortcut::Clipboard,
            Self::Launcher => Shortcut::Launcher,
            Self::Park => Shortcut::Park,
            Self::Parked => Shortcut::Parked,
            Self::Terminal => Shortcut::Terminal,
            Self::Search => Shortcut::Search,
        }
    }

    pub fn label(self) -> &'static str {
        self.shortcut().about().name
    }

    /// Setup's id for the app that does this, or Windows' own program.
    pub fn app(self) -> &'static str {
        match self {
            Self::ControlCentre => "control-centre",
            Self::Screenshot | Self::CopyText => "screenshot",
            Self::Clipboard => "clipboard",
            Self::Launcher => "launcher",
            Self::Park | Self::Parked => "workspaces",
            Self::Terminal => "wt",
            Self::Search => "search",
        }
    }

    pub fn arguments(self) -> &'static [&'static str] {
        match self {
            Self::ControlCentre => &[],
            Self::Screenshot => &["capture"],
            Self::CopyText => &["capture", "text"],
            Self::Clipboard => &["popup", "--show"],
            Self::Launcher | Self::Search => &["--toggle"],
            Self::Park => &["--park"],
            Self::Parked => &["--parked"],
            // Shows the one that is open, or opens the first one.
            Self::Terminal => &["-w", "_quake", "focus-tab", "-t", "0"],
        }
    }
}

/// The user's settings that matter here. Unreadable values fall back to the
/// defaults, and recording falls back to off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub record_clipboard: bool,
    /// In the order of [`Action::ALL`].
    keys: [Keys; Action::ALL.len()],
    /// What the Windows key alone opens instead of Start.
    pub windows_key: Option<Action>,
}

impl Preferences {
    /// `settings` is the shared settings file, `saved` the shortcuts in it.
    pub fn load(settings: &Path, saved: &Saved) -> Self {
        let record = open_store(settings)
            .ok()
            .and_then(|mut store| store.get(HELPER_RECORD_CLIPBOARD).ok());
        let opens = saved.windows_key();
        Self {
            record_clipboard: record == Some(SettingValue::Bool(true)),
            keys: Action::ALL.map(|action| saved.keys(action.shortcut())),
            windows_key: Action::ALL
                .into_iter()
                .find(|action| opens == Some(action.shortcut())),
        }
    }

    pub fn hotkey(&self, action: Action) -> Keys {
        self.keys[action as usize]
    }
}

pub fn set_record_clipboard(settings: &Path, on: bool) -> Result<(), String> {
    open_store(settings)?
        .set(
            HELPER_RECORD_CLIPBOARD,
            SettingValue::Bool(on),
            Default::default(),
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
}

type Store = SettingsStore<PerUserConfigBackend, MemoryPersistence>;

fn open_store(path: &Path) -> Result<Store, String> {
    let mut registry = Registry::new();
    register_providers(&mut registry).map_err(|error| error.to_string())?;
    SettingsStore::open(
        registry,
        PerUserConfigBackend::new(path),
        MemoryPersistence::new(),
    )
    .map_err(|error| error.to_string())
}

/// Tells the Windows key pressed alone from Win+E and the like.
#[derive(Default)]
pub struct WindowsKey {
    alone: bool,
}

impl WindowsKey {
    /// Hears every key. `held` is whether Ctrl, Alt or Shift is down too.
    /// True when the Windows key comes up and nothing was pressed with it.
    pub fn hear(&mut self, key: u32, down: bool, held: bool) -> bool {
        let windows = matches!(key, 0x5B | 0x5C);
        if down {
            self.alone = windows && !held;
            return false;
        }
        windows && std::mem::take(&mut self.alone) && !held
    }
}

/// Windows Terminal, which is only a link in this folder, not a normal file.
pub fn find_terminal(local_app_data: &Path) -> Option<PathBuf> {
    let link = local_app_data.join("Microsoft/WindowsApps/wt.exe");
    std::fs::symlink_metadata(&link).is_ok().then_some(link)
}

/// Whether a Windows Terminal window is the drop-down one: at the top of its
/// screen, as wide as that, and not as high. Windows gives it no mark.
/// Both are left, top, right, bottom; `edge` is the invisible border.
pub fn drops_down(window: [i32; 4], screen: [i32; 4], edge: i32) -> bool {
    let near = |a: i32, b: i32| (a - b).abs() <= edge;
    near(window[0], screen[0])
        && near(window[1], screen[1])
        && near(window[2], screen[2])
        && window[3] < screen[3] - edge
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_windows_key_by_itself_counts() {
        let (win, right, e) = (0x5B, 0x5C, 0x45);
        let mut key = WindowsKey::default();
        let mut press = |keys: &[(u32, bool)], held| {
            let heard: Vec<bool> = keys
                .iter()
                .map(|(k, down)| key.hear(*k, *down, held))
                .collect();
            heard.contains(&true)
        };
        assert!(press(&[(win, true), (win, false)], false));
        assert!(press(
            &[(right, true), (right, true), (right, false)],
            false
        ));
        // Win+E, in both orders of letting go, and Ctrl+Win.
        assert!(!press(
            &[(win, true), (e, true), (e, false), (win, false)],
            false
        ));
        assert!(!press(
            &[(win, true), (e, true), (win, false), (e, false)],
            false
        ));
        assert!(!press(&[(win, true), (win, false)], true));
        // Win+L locks, and nobody hears the keys come up.
        assert!(!press(&[(win, true), (0x4C, true)], false));
        assert!(press(&[(win, true), (win, false)], false));
        assert!(!press(&[(win, false)], false));
    }

    #[test]
    fn the_drop_down_terminal_is_told_from_other_windows() {
        let screen = [0, 0, 2560, 1400];
        assert!(drops_down([-8, 0, 2568, 700], screen, 16));
        // Maximised, snapped to the left, and a normal window.
        assert!(!drops_down([-8, -8, 2568, 1408], screen, 16));
        assert!(!drops_down([-8, 0, 1288, 700], screen, 16));
        assert!(!drops_down([-8, 300, 2568, 900], screen, 16));
    }

    #[test]
    fn recording_is_off_until_turned_on_and_off_when_unreadable() {
        let folder = tempfile::tempdir().unwrap();
        let settings = folder.path().join("config.json");
        let load = || Preferences::load(&settings, &Saved::from_file(&settings));
        assert!(!load().record_clipboard);
        assert_eq!(load().windows_key, None);

        set_record_clipboard(&settings, true).unwrap();
        assert!(load().record_clipboard);
        let mut store = open_store(&settings).unwrap();
        for (key, value) in [
            ("hotkeys.park", "Ctrl+Alt+F2"),
            ("hotkeys.windows_key", "search"),
        ] {
            store.set(key, value.into(), Default::default()).unwrap();
        }
        assert_eq!(load().hotkey(Action::Park).to_string(), "Ctrl+Alt+F2");
        assert_eq!(load().hotkey(Action::Parked).to_string(), "Ctrl+Alt+Up");
        assert_eq!(load().windows_key, Some(Action::Search));

        std::fs::write(&settings, "not json").unwrap();
        assert!(!load().record_clipboard);
        assert!(set_record_clipboard(&settings, true).is_err());
    }
}
