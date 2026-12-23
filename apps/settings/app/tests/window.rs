use settings::{SettingRule, SettingValue};
use settings_app::prefs::{Call, Pretend, Where};
use settings_app::{
    choice_name, describe, model_name, models, open_store, parse, schemas, search, show, Found,
    Store, PAGES,
};
use std::collections::HashSet;

fn open(config: &std::path::Path) -> Result<Store, String> {
    open_store(config, Box::new(Pretend::default()))
}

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
    assert_eq!(first("theme of"), "appearance.theme");
    assert_eq!(first("extensions"), "windows.files.endings");
    assert_eq!(first("acceleration"), "windows.mouse.precision");
    assert_eq!(first("sunset"), "appearance.dark_when");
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
        if let SettingRule::Choice { options } = schema.rule() {
            let names: HashSet<_> = options
                .iter()
                .map(|o| choice_name(schema.key(), o))
                .collect();
            assert_eq!(names.len(), options.len(), "{}", schema.key());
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
    open(&config)
        .unwrap()
        .set("appearance.theme", "dark".into(), Default::default())
        .unwrap();
    let mut store = open(&config).unwrap();
    assert_eq!(store.record_outside_changes().unwrap(), 0);
    let id = store.open_changes().next().unwrap().id;
    store.undo(id, Default::default()).unwrap();
    let mut store = open(&config).unwrap();
    assert_eq!(store.get("appearance.theme").unwrap(), "system".into());
    assert_eq!(store.open_changes().count(), 0);
}

#[test]
fn a_pasted_pet_code_joins_the_choices() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(&folder.path().join("config.json")).unwrap();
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
}

#[test]
fn choices_in_windows_are_changed_and_undone() {
    let folder = tempfile::tempdir().unwrap();
    let config = folder.path().join("config.json");
    let mut windows = Pretend::default();
    // Dark mode is a 0 in Windows, and a number nobody knows is left alone.
    windows.0.insert(Where::Call(Call::LightOrDark), 0);
    windows.0.insert(Where::Call(Call::WheelLines), u32::MAX);
    let mut store = open_store(&config, Box::new(windows)).unwrap();
    assert_eq!(store.get("windows.look.mode").unwrap(), "Dark".into());
    assert_eq!(store.get("windows.mouse.lines").unwrap(), 3.into());
    assert_eq!(store.get("windows.files.endings").unwrap(), false.into());

    // What was chosen in Windows before is not a change made here.
    assert_eq!(store.record_outside_changes().unwrap(), 0);
    let done = store.set("windows.files.endings", true.into(), Default::default());
    assert!(done.unwrap().is_success());
    assert_eq!(store.get("windows.files.endings").unwrap(), true.into());
    let id = store.open_changes().next().unwrap().id;
    store.undo(id, Default::default()).unwrap();
    assert_eq!(store.get("windows.files.endings").unwrap(), false.into());

    let wrong = store.set("windows.mouse.speed", 21.into(), Default::default());
    assert!(wrong.is_err(), "Windows has no speed 21");
    // None of it is in the file that LyfeOS apps share.
    let shared = std::fs::read_to_string(&config).unwrap_or_default();
    assert!(!shared.contains("windows."));
}

#[test]
fn a_model_is_picked_by_name_for_the_chosen_engine() {
    let folder = tempfile::tempdir().unwrap();
    let store = &mut open(&folder.path().join("config.json")).unwrap();
    let set = |store: &mut Store, key: &str, value: &str| {
        store.set(key, value.into(), Default::default()).unwrap();
    };
    let shown = |store: &mut Store| {
        let (choices, now) = models(store, "echo.model").unwrap();
        let names: Vec<String> = choices.iter().map(|(name, _)| name.clone()).collect();
        let now = choices.iter().find(|(_, id)| *id == now).unwrap();
        (names.join(" "), now.0.clone())
    };
    // A local model's name is typed.
    assert!(models(store, "echo.model").is_none());
    set(store, "echo.engine", "claude api");
    let haiku = ("Haiku Sonnet Opus Fable".to_string(), "Haiku".to_string());
    assert_eq!(shown(store), haiku);
    set(store, "echo.model", "claude-sonnet-5-6");
    assert_eq!(shown(store).1, "Sonnet");
    assert_eq!(
        model_name("echo.model", "claude-sonnet-5-6"),
        Some("Sonnet")
    );
    // A model of another service gives way to this one's default.
    set(store, "echo.engine", "openai api");
    assert_eq!(
        shown(store),
        ("Luna Terra Sol Astra".into(), "Terra".into())
    );
    set(store, "echo.engine", "codex");
    assert_eq!(shown(store).1, "Codex decides");
    set(store, "echo.model", "gpt-7-new");
    assert_eq!(shown(store).1, "gpt-7-new");
    assert!(models(store, "echo.big_model").is_none());
}
