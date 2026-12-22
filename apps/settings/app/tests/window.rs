use settings::{SettingRule, SettingValue};
use settings_app::{describe, next_value, open_store, parse, schemas, search, show, Found, PAGES};
use std::collections::HashSet;

fn first(query: &str) -> String {
    match search(query, &schemas()).first() {
        Some(Found::Setting(schema)) => schema.key().to_owned(),
        Some(Found::Page(page)) => page.address.to_owned(),
        None => String::new(),
    }
}

#[test]
fn every_setting_has_a_name_and_every_page_is_listed_once() {
    let mut names = HashSet::new();
    for schema in schemas() {
        let name = describe(schema.key()).name;
        assert_ne!(name, schema.key(), "add a name for this setting");
        assert!(names.insert(name), "{}", schema.key());
    }
    let mut addresses = HashSet::new();
    for page in PAGES {
        assert!(addresses.insert(page.address), "{}", page.address);
    }
}

#[test]
fn one_box_finds_settings_and_windows_pages() {
    assert_eq!(first("theme"), "appearance.theme");
    assert_eq!(first("clipboard shortcut"), "clipboard.hotkey");
    assert_eq!(first("bluetooth"), "bluetooth");
    assert_eq!(first("wallpaper"), "personalization-background");
    assert_eq!(first("Uninstall"), "appsfeatures");
    assert_eq!(first("zzz"), "");
    assert_eq!(search("", &schemas()).len(), schemas().len() + PAGES.len());
}

#[test]
fn default_values_read_back_as_shown() {
    for schema in schemas() {
        let text = show(schema.key(), schema.default_value());
        assert_eq!(parse(&schema, &text).as_ref(), Ok(schema.default_value()));
        if matches!(
            schema.rule(),
            SettingRule::Boolean | SettingRule::Choice { .. }
        ) {
            let next = next_value(&schema, schema.default_value()).unwrap();
            assert_ne!(&next, schema.default_value());
        }
    }
}

#[test]
fn sizes_and_times_are_typed_as_people_say_them() {
    let schemas = schemas();
    let read = |key: &str, text: &str| {
        let schema = schemas.iter().find(|schema| schema.key() == key).unwrap();
        parse(schema, text)
    };
    let size = "clipboard.retention.max_entry_bytes";
    assert_eq!(read(size, "8 mb"), Ok(SettingValue::Integer(8 << 20)));
    assert!(read(size, "8 days").is_err());
    assert!(read(size, "9999999999999 GB").is_err());
    let quiet = "notifications.quiet_hours.start_minute";
    assert_eq!(read(quiet, "21:30"), Ok(SettingValue::Integer(1290)));
    assert!(read(quiet, "25:00").is_err());
}

#[test]
fn changes_are_kept_between_openings_and_undone() {
    let folder = tempfile::tempdir().unwrap();
    let config = folder.path().join("config.json");
    open_store(&config)
        .unwrap()
        .set("appearance.theme", "dark".into(), Default::default())
        .unwrap();
    let mut store = open_store(&config).unwrap();
    assert_eq!(store.record_outside_changes().unwrap(), 0);
    let id = store.open_changes().next().unwrap().id;
    store.undo(id, Default::default()).unwrap();
    let mut store = open_store(&config).unwrap();
    assert_eq!(store.get("appearance.theme").unwrap(), "system".into());
    assert_eq!(store.open_changes().count(), 0);
}
