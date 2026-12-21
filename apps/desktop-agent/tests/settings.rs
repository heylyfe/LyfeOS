use desktop_agent::EchoSettings;
use settings::{
    register_providers, Consent, MemoryPersistence, PerUserConfigBackend, Registry, SettingValue,
    SettingsStore, ECHO_DRIVE_ENABLED,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_PATH: AtomicU64 = AtomicU64::new(1);

fn temp_path() -> PathBuf {
    let id = NEXT_PATH.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "lyfeos-echo-settings-{}-{id}.json",
        std::process::id()
    ))
}

#[test]
fn drive_is_default_off_and_only_changes_through_settings() {
    let path = temp_path();
    let mut registry = Registry::new();
    register_providers(&mut registry).unwrap();
    let mut store = SettingsStore::open(
        registry,
        PerUserConfigBackend::new(&path),
        MemoryPersistence::new(),
    )
    .unwrap();
    assert!(!EchoSettings::load(Some(&path)).unwrap().drive_enabled);
    store
        .set(
            ECHO_DRIVE_ENABLED,
            SettingValue::Bool(true),
            Consent::Granted,
        )
        .unwrap();
    assert!(EchoSettings::load(Some(&path)).unwrap().drive_enabled);
    store
        .set(
            ECHO_DRIVE_ENABLED,
            SettingValue::Bool(false),
            Consent::Granted,
        )
        .unwrap();
    assert!(!EchoSettings::load(Some(&path)).unwrap().drive_enabled);
    let _ = std::fs::remove_file(path);
}
