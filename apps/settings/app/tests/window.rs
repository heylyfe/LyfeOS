use settings::{SettingRule, SettingValue};
use settings_app::{
    describe, model_name, model_names, next_model, next_value, open_store, parse, pick_model,
    schemas, search, show, Found, Store, PAGES,
};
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

#[test]
fn a_pasted_pet_code_joins_the_choices() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open_store(&folder.path().join("config.json")).unwrap();
    let code = format!("PET1|Dot|{0}|{0}", "4".repeat(256));
    let chosen = |store: &mut settings_app::Store| match store.get("jarvis.pill.companion") {
        Ok(SettingValue::String(id)) => settings_app::pet_name(&id),
        other => panic!("{other:?}"),
    };

    settings_app::adopt(&mut store, &format!(" {code}\n")).unwrap();
    assert_eq!(chosen(&mut store), "Dot");
    settings_app::adopt(&mut store, "mochi").unwrap();
    assert_eq!(chosen(&mut store), "Mochi the cat");
    settings_app::adopt(&mut store, "dot").unwrap();
    assert_eq!(chosen(&mut store), "Dot");
    assert!(settings_app::adopt(&mut store, &code[..300]).is_err());
    assert!(settings_app::adopt(&mut store, "dinosaur").is_err());
    let mine = store.get("jarvis.pill.my_pets").unwrap();
    assert_eq!(mine, SettingValue::StringList(vec![code]), "kept once");

    // Round once: Dot, nobody, then the first pet again.
    settings_app::next_pet(&mut store).unwrap();
    assert_eq!(chosen(&mut store), "none");
    settings_app::next_pet(&mut store).unwrap();
    assert_eq!(chosen(&mut store), "Miso the sunset cat");
}

#[test]
fn a_model_is_picked_by_name_for_the_chosen_engine() {
    let folder = tempfile::tempdir().unwrap();
    let store = &mut open_store(&folder.path().join("config.json")).unwrap();
    let key = "echo.model";
    let saved = |store: &mut Store| store.get(key).unwrap().as_str().unwrap().to_owned();
    // A local model's name is typed.
    assert!(model_names(store, key).is_empty() && model_name(store, key).is_none());
    pick_model(store, key, "LFM 3 1.7B").unwrap();
    assert_eq!(saved(store), "LFM 3 1.7B");

    let engine = |store: &mut Store, name: &str| {
        store
            .set("echo.engine", name.into(), Default::default())
            .unwrap();
    };
    engine(store, "claude api");
    pick_model(store, key, "sonnet").unwrap();
    assert_eq!(saved(store), "claude-sonnet-5-6");
    assert_eq!(model_name(store, key).unwrap(), "Sonnet");
    // A model of another service gives way to this one's default.
    engine(store, "openai api");
    assert_eq!(model_names(store, key), ["Luna", "Terra", "Sol", "Astra"]);
    assert_eq!(model_name(store, key).unwrap(), "Terra");
    for name in ["Sol", "Astra", "Luna", "Terra"] {
        next_model(store, key).unwrap();
        assert_eq!(model_name(store, key).unwrap(), name);
    }
    engine(store, "codex");
    pick_model(store, key, "").unwrap();
    assert_eq!(model_name(store, key).unwrap(), "Codex's own choice");
    next_model(store, key).unwrap();
    assert_eq!(saved(store), "gpt-6-luna");
    assert!(model_names(store, "echo.big_model").is_empty());
}
