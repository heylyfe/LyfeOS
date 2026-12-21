#![forbid(unsafe_code)]

mod backend;
mod config_backend;
mod history;
mod persistence;
mod providers;
mod registry;
mod schema;
mod store;
mod value;

pub use backend::{BackendError, BackendKind, Consent, SettingsBackend};
pub use config_backend::{PerUserConfigBackend, CONFIG_FILE_VERSION};
pub use history::{ApplyReport, ChangeKind, ChangeRecord, PersistenceStatus};
pub use persistence::{
    FilePersistence, MemoryPersistence, Persistence, PersistenceError, PersistentState,
};
pub use providers::{
    clipboard_config_from_values, clipboard_values, effective_reduced_motion,
    normalize_clipboard_hotkey, normalize_excluded_apps, register_providers, schema_for_key,
    theme_background, ClipboardSettingsProvider, PillSettingsProvider, ProviderError,
    ReducedMotionSettingsProvider, ResolvedTheme, ThemePreference, ThemeSettingsProvider,
    UpdaterSettingsProvider, CLIPBOARD_EXCLUDED_APPS, CLIPBOARD_HOTKEY, CLIPBOARD_MAX_AGE_SECONDS,
    CLIPBOARD_MAX_ENTRIES, CLIPBOARD_MAX_ENTRY_BYTES, CLIPBOARD_MAX_TOTAL_BYTES,
    CLIPBOARD_SENSITIVE_FILTER, JARVIS_PILL_ENABLED, JARVIS_PILL_REDUCED_MOTION,
    JARVIS_PILL_SHOW_OVER_FULLSCREEN, REDUCED_MOTION_SETTING, THEME_SETTING, UPDATES_AUTOMATIC,
    UPDATES_CHANNEL, UPDATES_PINNED_VERSION,
};
pub use registry::{Registry, RegistryError, SettingsProvider};
pub use schema::{
    is_protected_key, validate_key, Privilege, SafetyClass, SchemaError, SettingRule,
    SettingSchema, ValidationError, PROTECTED_KEY_PREFIXES,
};
pub use store::{SettingsError, SettingsStore};
pub use value::{SettingValue, ValueType};
