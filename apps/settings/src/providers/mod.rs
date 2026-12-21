mod clipboard;
mod pill;
mod theme;
mod updater;

pub use clipboard::{
    clipboard_config_from_values, clipboard_values, normalize_clipboard_hotkey,
    normalize_excluded_apps, ClipboardSettingsProvider, CLIPBOARD_EXCLUDED_APPS, CLIPBOARD_HOTKEY,
    CLIPBOARD_MAX_AGE_SECONDS, CLIPBOARD_MAX_ENTRIES, CLIPBOARD_MAX_ENTRY_BYTES,
    CLIPBOARD_MAX_TOTAL_BYTES, CLIPBOARD_SENSITIVE_FILTER,
};
pub use pill::{
    PillSettingsProvider, JARVIS_PILL_ENABLED, JARVIS_PILL_REDUCED_MOTION,
    JARVIS_PILL_SHOW_OVER_FULLSCREEN,
};
pub use theme::{
    effective_reduced_motion, theme_background, ReducedMotionSettingsProvider, ResolvedTheme,
    ThemePreference, ThemeSettingsProvider, REDUCED_MOTION_SETTING, THEME_SETTING,
};
pub use updater::{
    UpdaterSettingsProvider, UPDATES_AUTOMATIC, UPDATES_CHANNEL, UPDATES_PINNED_VERSION,
};

use crate::{Registry, RegistryError, SettingSchema, SettingsProvider};
use std::error::Error;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderError {
    pub message: String,
}

impl ProviderError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for ProviderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for ProviderError {}

pub fn register_providers(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register_provider(&ThemeSettingsProvider)?;
    registry.register_provider(&ReducedMotionSettingsProvider)?;
    registry.register_provider(&ClipboardSettingsProvider)?;
    registry.register_provider(&UpdaterSettingsProvider)?;
    registry.register_provider(&PillSettingsProvider)?;
    Ok(())
}

pub fn schema_for_key(key: &str) -> Option<SettingSchema> {
    ThemeSettingsProvider
        .settings()
        .into_iter()
        .chain(ReducedMotionSettingsProvider.settings())
        .chain(ClipboardSettingsProvider.settings())
        .chain(UpdaterSettingsProvider.settings())
        .chain(PillSettingsProvider.settings())
        .find(|schema| schema.key() == key)
}
