use settings::{
    FilePersistence, PerUserConfigBackend, Registry, SettingRule, SettingSchema, SettingValue,
    SettingsProvider, SettingsStore, ThemePreference, THEME_SETTING,
};
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

pub const SKETCH_MEMORY_CAP_MB: &str = "sketch.memory_cap_mb";
pub const SKETCH_AUTOSAVE_SECONDS: &str = "sketch.autosave_seconds";

#[derive(Clone, Debug)]
pub struct ConfigError(pub String);

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Error for ConfigError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SketchConfig {
    pub memory_cap_bytes: usize,
    pub autosave_seconds: u64,
}

impl Default for SketchConfig {
    fn default() -> Self {
        Self {
            memory_cap_bytes: crate::DEFAULT_MEMORY_CAP,
            autosave_seconds: 120,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadedSettings {
    pub sketch: SketchConfig,
    pub theme: ThemePreference,
}

impl Default for LoadedSettings {
    fn default() -> Self {
        Self {
            sketch: SketchConfig::default(),
            theme: ThemePreference::System,
        }
    }
}

struct SketchSettingsProvider;

impl SettingsProvider for SketchSettingsProvider {
    fn settings(&self) -> Vec<SettingSchema> {
        vec![
            SettingSchema::new(
                SKETCH_MEMORY_CAP_MB,
                SettingValue::Integer(1024),
                SettingRule::Integer {
                    min: Some(64),
                    max: Some(4096),
                },
            )
            .expect("valid Sketch memory schema"),
            SettingSchema::new(
                SKETCH_AUTOSAVE_SECONDS,
                SettingValue::Integer(120),
                SettingRule::Integer {
                    min: Some(30),
                    max: Some(3600),
                },
            )
            .expect("valid Sketch autosave schema"),
        ]
    }
}

pub fn default_settings_path() -> Result<PathBuf, ConfigError> {
    PerUserConfigBackend::default_path().map_err(|error| ConfigError(error.to_string()))
}

pub fn default_brush_dir() -> Result<PathBuf, ConfigError> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")));
    let base = base
        .ok_or_else(|| ConfigError("cannot determine the roaming app-data directory".to_owned()))?;
    Ok(base.join("LyfeOS").join("Sketch").join("brushes"))
}

pub fn default_recovery_dir() -> Result<PathBuf, ConfigError> {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")));
    let base = base
        .ok_or_else(|| ConfigError("cannot determine the local app-data directory".to_owned()))?;
    Ok(base.join("LyfeOS").join("Sketch").join("recovery"))
}

pub fn load_settings() -> Result<LoadedSettings, ConfigError> {
    load_settings_from(default_settings_path()?)
}

pub fn load_settings_from(path: impl Into<PathBuf>) -> Result<LoadedSettings, ConfigError> {
    let path = path.into();
    let mut store = open_store(&path)?;
    let memory = store
        .get(SKETCH_MEMORY_CAP_MB)
        .map_err(|error| ConfigError(error.to_string()))?
        .as_integer()
        .ok_or_else(|| ConfigError("Sketch memory cap must be an integer".to_owned()))?;
    let autosave = store
        .get(SKETCH_AUTOSAVE_SECONDS)
        .map_err(|error| ConfigError(error.to_string()))?
        .as_integer()
        .ok_or_else(|| ConfigError("Sketch autosave interval must be an integer".to_owned()))?;
    let theme = store
        .get(THEME_SETTING)
        .map_err(|error| ConfigError(error.to_string()))?
        .as_str()
        .ok_or_else(|| ConfigError("theme must be a string".to_owned()))
        .and_then(|value| {
            ThemePreference::from_str(value).map_err(|error| ConfigError(error.to_string()))
        })?;
    Ok(LoadedSettings {
        sketch: SketchConfig {
            memory_cap_bytes: (memory as usize) * 1024 * 1024,
            autosave_seconds: autosave as u64,
        },
        theme,
    })
}

pub fn set_setting_from_str(
    path: &Path,
    key: &str,
    value: &str,
) -> Result<LoadedSettings, ConfigError> {
    let value = parse_setting_value(key, value)?;
    let mut store = open_store(path)?;
    store
        .set(key, value, settings::Consent::NotGranted)
        .map_err(|error| ConfigError(error.to_string()))?;
    load_settings_from(path)
}

fn parse_setting_value(key: &str, value: &str) -> Result<SettingValue, ConfigError> {
    match key {
        SKETCH_MEMORY_CAP_MB => parse_integer(value, 64, 4096, key).map(SettingValue::Integer),
        SKETCH_AUTOSAVE_SECONDS => parse_integer(value, 30, 3600, key).map(SettingValue::Integer),
        THEME_SETTING => ThemePreference::from_str(value)
            .map(|theme| SettingValue::from(theme.as_str()))
            .map_err(|error| ConfigError(error.to_string())),
        _ => Err(ConfigError(format!("unknown Sketch setting: {key}"))),
    }
}

fn parse_integer(value: &str, minimum: i64, maximum: i64, key: &str) -> Result<i64, ConfigError> {
    let value = value
        .parse::<i64>()
        .map_err(|_| ConfigError(format!("{key} must be an integer")))?;
    if !(minimum..=maximum).contains(&value) {
        return Err(ConfigError(format!(
            "{key} must be between {minimum} and {maximum}"
        )));
    }
    Ok(value)
}

fn open_store(
    path: &Path,
) -> Result<SettingsStore<PerUserConfigBackend, FilePersistence>, ConfigError> {
    let provider = SketchSettingsProvider;
    let mut registry = Registry::new();
    settings::register_providers(&mut registry)
        .and_then(|()| registry.register_provider(&provider))
        .map_err(|error| ConfigError(error.to_string()))?;
    let mut backend = PerUserConfigBackend::new(path);
    backend
        .register_provider(&provider)
        .map_err(|error| ConfigError(error.to_string()))?;
    SettingsStore::open(
        registry,
        backend,
        FilePersistence::new(path.with_file_name("history.bin")),
    )
    .map_err(|error| ConfigError(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_one_gib_and_two_minutes() {
        let root =
            std::env::temp_dir().join(format!("sketch-config-default-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let loaded = load_settings_from(root.join("config.json")).unwrap();
        assert_eq!(loaded.sketch, SketchConfig::default());
        assert_eq!(loaded.theme, ThemePreference::System);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn settings_round_trip_through_the_shared_store() {
        let root = std::env::temp_dir().join(format!("sketch-config-set-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let path = root.join("config.json");
        let loaded = set_setting_from_str(&path, SKETCH_MEMORY_CAP_MB, "2048").unwrap();
        assert_eq!(loaded.sketch.memory_cap_bytes, 2 * 1024 * 1024 * 1024);
        let loaded = set_setting_from_str(&path, SKETCH_AUTOSAVE_SECONDS, "60").unwrap();
        assert_eq!(loaded.sketch.autosave_seconds, 60);
        let loaded = set_setting_from_str(&path, THEME_SETTING, "high-contrast").unwrap();
        assert_eq!(loaded.theme, ThemePreference::HighContrast);
        assert!(set_setting_from_str(&path, SKETCH_MEMORY_CAP_MB, "1").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
