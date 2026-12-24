use hotkeys::{Keys, Saved, Shortcut};
use notifications_core::settings::{
    config_from_values as notification_config_from_values, NotificationSettingsProvider,
};
use notifications_core::NotificationConfig;
use screenshot_config::{validate_save_folder, CaptureMode, Hotkey, ScreenshotConfig};
use settings::{
    register_providers, screenshot_config_from_values, FilePersistence, PerUserConfigBackend,
    Registry, SettingValue, SettingsStore, SCREENSHOT_ANNOTATE, SCREENSHOT_AUTO_SAVE,
    SCREENSHOT_DEFAULT_MODE, SCREENSHOT_HOTKEY, SCREENSHOT_NOTEPAD_VAULT, SCREENSHOT_NOTIFICATION,
    SCREENSHOT_SAVE_FOLDER, SCREENSHOT_SOUND,
};
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

#[derive(Clone, Debug)]
pub struct LoadedSettings {
    pub screenshot: ScreenshotConfig,
    pub notifications: NotificationConfig,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigLoadError(pub String);

impl fmt::Display for ConfigLoadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Error for ConfigLoadError {}

/// Whether no other LyfeOS shortcut in the settings file `saved` has these keys.
pub fn validate_hotkeys(capture: &Hotkey, saved: &Saved) -> Result<(), ConfigLoadError> {
    let keys = Keys::parse(&capture.to_string()).map_err(ConfigLoadError)?;
    match saved.clash(Shortcut::Screenshot, keys) {
        Some(other) => Err(ConfigLoadError(format!(
            "{keys} already belongs to {}; choose another capture hotkey",
            other.about().name
        ))),
        None => Ok(()),
    }
}

pub fn default_settings_path() -> Result<PathBuf, ConfigLoadError> {
    PerUserConfigBackend::default_path().map_err(|error| ConfigLoadError(error.message))
}

pub fn parse_setting_value(key: &str, value: &str) -> Result<SettingValue, ConfigLoadError> {
    match key {
        SCREENSHOT_HOTKEY => {
            let hotkey = Hotkey::from_str(value).map_err(|error| ConfigLoadError(error.message))?;
            validate_hotkeys(&hotkey, &Saved::load())?;
            Ok(SettingValue::from(hotkey.to_string()))
        }
        SCREENSHOT_DEFAULT_MODE => CaptureMode::from_str(value)
            .map(|mode| SettingValue::from(mode.as_str()))
            .map_err(|error| ConfigLoadError(error.message)),
        SCREENSHOT_SAVE_FOLDER | SCREENSHOT_NOTEPAD_VAULT => validate_save_folder(value)
            .map(|()| SettingValue::from(value))
            .map_err(|error| ConfigLoadError(error.message)),
        SCREENSHOT_AUTO_SAVE | SCREENSHOT_SOUND | SCREENSHOT_NOTIFICATION | SCREENSHOT_ANNOTATE => {
            match value {
                "true" => Ok(SettingValue::Bool(true)),
                "false" => Ok(SettingValue::Bool(false)),
                _ => Err(ConfigLoadError(format!("{key} must be true or false"))),
            }
        }
        _ => Err(ConfigLoadError(format!(
            "unknown Screenshot setting: {key}"
        ))),
    }
}

pub fn set_setting_from_str(
    path: &Path,
    key: &str,
    value: &str,
) -> Result<LoadedSettings, ConfigLoadError> {
    let value = parse_setting_value(key, value)?;
    write_setting(path, key, value)?;
    load_settings_from(path)
}

pub fn load_settings() -> Result<LoadedSettings, ConfigLoadError> {
    load_settings_from(default_settings_path()?)
}

pub fn load_settings_from(path: impl Into<PathBuf>) -> Result<LoadedSettings, ConfigLoadError> {
    let path = path.into();
    let mut registry = Registry::new();
    register_providers(&mut registry).map_err(|error| ConfigLoadError(error.to_string()))?;
    registry
        .register_provider(&NotificationSettingsProvider)
        .map_err(|error| ConfigLoadError(error.to_string()))?;
    let keys = registry
        .schemas()
        .map(|schema| schema.key().to_owned())
        .collect::<Vec<_>>();
    let history = path.with_file_name("history.bin");
    let mut store = SettingsStore::open(
        registry,
        config_backend(&path)?,
        FilePersistence::new(history),
    )
    .map_err(|error| ConfigLoadError(error.to_string()))?;
    let mut values = BTreeMap::<String, SettingValue>::new();
    for key in keys {
        let value = store
            .get(&key)
            .map_err(|error| ConfigLoadError(error.to_string()))?;
        values.insert(key, value);
    }
    let screenshot =
        screenshot_config_from_values(&values).map_err(|error| ConfigLoadError(error.message))?;
    validate_hotkeys(&screenshot.hotkey, &Saved::from_file(&path))?;
    Ok(LoadedSettings {
        screenshot,
        notifications: notification_config_from_values(&values)
            .map_err(|error| ConfigLoadError(error.message))?,
    })
}

pub fn write_setting(path: &Path, key: &str, value: SettingValue) -> Result<(), ConfigLoadError> {
    let mut registry = Registry::new();
    register_providers(&mut registry).map_err(|error| ConfigLoadError(error.to_string()))?;
    registry
        .register_provider(&NotificationSettingsProvider)
        .map_err(|error| ConfigLoadError(error.to_string()))?;
    let history = path.with_file_name("history.bin");
    let mut store = SettingsStore::open(
        registry,
        config_backend(path)?,
        FilePersistence::new(history),
    )
    .map_err(|error| ConfigLoadError(error.to_string()))?;
    store
        .set(key, value, settings::Consent::NotGranted)
        .map_err(|error| ConfigLoadError(error.to_string()))?;
    Ok(())
}

fn config_backend(path: &Path) -> Result<PerUserConfigBackend, ConfigLoadError> {
    let mut backend = PerUserConfigBackend::new(path);
    backend
        .register_provider(&NotificationSettingsProvider)
        .map_err(|error| ConfigLoadError(error.to_string()))?;
    Ok(backend)
}
