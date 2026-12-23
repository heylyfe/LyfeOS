//! What the tray helper opens, with which hotkey, and where those apps are.

use settings::{
    register_providers, MemoryPersistence, PerUserConfigBackend, Registry, SettingValue,
    SettingsStore, CLIPBOARD_HOTKEY, HELPER_RECORD_CLIPBOARD, SCREENSHOT_HOTKEY,
};
use std::path::{Path, PathBuf};

pub const MOD_ALT: u32 = 1;
pub const MOD_CONTROL: u32 = 2;
pub const MOD_SHIFT: u32 = 4;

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
}

impl Action {
    pub const ALL: [Self; 8] = [
        Self::ControlCentre,
        Self::Screenshot,
        Self::CopyText,
        Self::Clipboard,
        Self::Launcher,
        Self::Park,
        Self::Parked,
        Self::Terminal,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ControlCentre => "Control Centre",
            Self::Screenshot => "Take a screenshot",
            Self::CopyText => "Copy text from the screen",
            Self::Clipboard => "Clipboard history",
            Self::Launcher => "Launcher",
            Self::Park => "Park this window",
            Self::Parked => "Parked windows",
            Self::Terminal => "Drop-down terminal",
        }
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
        }
    }

    pub fn arguments(self) -> &'static [&'static str] {
        match self {
            Self::ControlCentre => &[],
            Self::Screenshot => &["capture"],
            Self::CopyText => &["capture", "text"],
            Self::Clipboard => &["popup", "--show"],
            Self::Launcher => &["--show"],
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
    screenshot: String,
    clipboard: String,
    launcher: String,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            record_clipboard: false,
            screenshot: "PrintScreen".into(),
            clipboard: "Ctrl+Alt+V".into(),
            launcher: "Ctrl+Space".into(),
        }
    }
}

impl Preferences {
    /// `settings` is the shared settings file, `launcher` Launcher's own one.
    pub fn load(settings: &Path, launcher: &Path) -> Self {
        let mut preferences = Self::default();
        if let Ok(mut store) = open_store(settings) {
            if let Ok(SettingValue::Bool(on)) = store.get(HELPER_RECORD_CLIPBOARD) {
                preferences.record_clipboard = on;
            }
            if let Ok(SettingValue::String(hotkey)) = store.get(SCREENSHOT_HOTKEY) {
                preferences.screenshot = hotkey;
            }
            if let Ok(SettingValue::String(hotkey)) = store.get(CLIPBOARD_HOTKEY) {
                preferences.clipboard = hotkey;
            }
        }
        let launcher = std::fs::read(launcher)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
        if let Some(hotkey) = launcher.as_ref().and_then(|json| json["hotkey"].as_str()) {
            preferences.launcher = hotkey.to_owned();
        }
        preferences
    }

    pub fn hotkey(&self, action: Action) -> &str {
        match action {
            Action::ControlCentre => "Ctrl+Alt+A",
            Action::Screenshot => &self.screenshot,
            Action::CopyText => "Ctrl+Alt+T",
            Action::Clipboard => &self.clipboard,
            Action::Launcher => &self.launcher,
            Action::Park => "Ctrl+Alt+Down",
            Action::Parked => "Ctrl+Alt+Up",
            Action::Terminal => "Ctrl+Alt+Enter",
        }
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

/// Modifiers and virtual key for `RegisterHotKey`.
pub fn parse_hotkey(text: &str) -> Option<(u32, u32)> {
    let (mut modifiers, mut key) = (0, None);
    for part in text.split('+').map(|part| part.trim().to_ascii_lowercase()) {
        match part.as_str() {
            "ctrl" | "control" => modifiers |= MOD_CONTROL,
            "alt" => modifiers |= MOD_ALT,
            "shift" => modifiers |= MOD_SHIFT,
            _ => {
                if key.replace(virtual_key(&part)?).is_some() {
                    return None;
                }
            }
        }
    }
    Some((modifiers, key?))
}

fn virtual_key(name: &str) -> Option<u32> {
    let named = [
        ("space", 0x20),
        ("enter", 0x0D),
        ("tab", 0x09),
        ("backspace", 0x08),
        ("delete", 0x2E),
        ("insert", 0x2D),
        ("home", 0x24),
        ("end", 0x23),
        ("pageup", 0x21),
        ("pagedown", 0x22),
        ("up", 0x26),
        ("down", 0x28),
        ("left", 0x25),
        ("right", 0x27),
        ("printscreen", 0x2C),
    ];
    if let Some((_, key)) = named.iter().find(|(known, _)| *known == name) {
        return Some(*key);
    }
    match name.as_bytes() {
        [key] if key.is_ascii_alphanumeric() => Some(u32::from(key.to_ascii_uppercase())),
        [b'f', digits @ ..] => std::str::from_utf8(digits)
            .ok()?
            .parse::<u32>()
            .ok()
            .filter(|number| (1..=24).contains(number))
            .map(|number| 0x6F + number),
        _ => None,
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

/// The app's current release as Setup installed it, else a build of it next to
/// this program.
pub fn find_app(install_root: &Path, own_folder: &Path, app: &str) -> Option<PathBuf> {
    setup_launcher::resolve(&install_root.join(app))
        .ok()
        .or_else(|| Some(own_folder.join(format!("{app}.exe"))))
        .filter(|exe| exe.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys_cover_every_default_and_reject_nonsense() {
        let preferences = Preferences::default();
        let parsed: Vec<_> = Action::ALL
            .iter()
            .map(|action| parse_hotkey(preferences.hotkey(*action)).unwrap())
            .collect();
        assert_eq!(parsed[0], (MOD_CONTROL | MOD_ALT, 0x41));
        assert_eq!(parsed[1], (0, 0x2C));
        assert_eq!(parsed[4], (MOD_CONTROL, 0x20));
        assert_eq!(
            parse_hotkey("ctrl + shift + f24"),
            Some((MOD_CONTROL | MOD_SHIFT, 0x87))
        );
        for bad in ["", "Ctrl", "Ctrl+A+B", "Ctrl+F25", "Ctrl+é", "Ctrl++"] {
            assert_eq!(parse_hotkey(bad), None, "{bad}");
        }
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
        let launcher = folder.path().join("launcher.json");
        assert_eq!(
            Preferences::load(&settings, &launcher),
            Preferences::default()
        );

        set_record_clipboard(&settings, true).unwrap();
        std::fs::write(&launcher, r#"{"hotkey":"Ctrl+Shift+L"}"#).unwrap();
        let loaded = Preferences::load(&settings, &launcher);
        assert!(loaded.record_clipboard);
        assert_eq!(loaded.hotkey(Action::Launcher), "Ctrl+Shift+L");

        std::fs::write(&settings, "not json").unwrap();
        assert!(!Preferences::load(&settings, &launcher).record_clipboard);
        assert!(set_record_clipboard(&settings, true).is_err());
    }

    #[test]
    fn finds_a_build_beside_the_helper() {
        let folder = tempfile::tempdir().unwrap();
        let missing = folder.path().join("nothing");
        assert_eq!(find_app(&missing, folder.path(), "clipboard"), None);
        let exe = folder.path().join("clipboard.exe");
        std::fs::write(&exe, b"").unwrap();
        assert_eq!(find_app(&missing, folder.path(), "clipboard"), Some(exe));
    }
}
