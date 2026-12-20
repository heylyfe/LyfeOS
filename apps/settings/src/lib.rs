#![forbid(unsafe_code)]

mod backend;
mod history;
mod persistence;
mod registry;
mod schema;
mod store;
mod value;

pub use backend::{BackendError, BackendKind, Consent, SettingsBackend};
pub use history::{ApplyReport, ChangeKind, ChangeRecord, PersistenceStatus};
pub use persistence::{
    FilePersistence, MemoryPersistence, Persistence, PersistenceError, PersistentState,
};
pub use registry::{Registry, RegistryError, SettingsProvider};
pub use schema::{
    is_protected_key, validate_key, Privilege, SafetyClass, SchemaError, SettingRule,
    SettingSchema, ValidationError, PROTECTED_KEY_PREFIXES,
};
pub use store::{SettingsError, SettingsStore};
pub use value::{SettingValue, ValueType};
