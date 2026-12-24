use design_tokens::ui::IconKind;
use launcher_core::catalog::installed_apps;
use launcher_core::config::{Config, Hotkey, MOD_ALT, MOD_CONTROL, VK_SPACE};
use launcher_core::fuzzy::score_item;
use launcher_core::{
    Item, ItemKind, LaunchTarget, Launcher, RankedItem, RecentStore, SearchProvider, TodayProvider,
};
use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use tempfile::TempDir;

fn item(id: &str, title: &str, path: &Path) -> Item {
    Item::new(
        id,
        title,
        format!("{title} subtitle"),
        ItemKind::WindowsApp,
        path.to_path_buf(),
    )
}

struct FakeToday {
    items: Vec<Item>,
}

impl TodayProvider for FakeToday {
    fn today(&mut self) -> Vec<Item> {
        self.items.clone()
    }
}

struct FakeSearch {
    apps: Vec<Item>,
    hits: Vec<RankedItem>,
    include_files: Rc<Cell<bool>>,
}

impl SearchProvider for FakeSearch {
    fn apps(&mut self) -> Vec<Item> {
        self.apps.clone()
    }

    fn search(&mut self, _query: &str, _limit: usize, include_files: bool) -> Vec<RankedItem> {
        self.include_files.set(include_files);
        self.hits.clone()
    }
}

fn write_setup_app(root: &Path, id: &str, release: char) -> PathBuf {
    let app = root.join(id);
    let release_id = release.to_string().repeat(64);
    let exe = app
        .join("releases")
        .join(release_id)
        .join("payload")
        .join("bin")
        .join(format!("{id}.exe"));
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, b"app").unwrap();
    fs::write(app.join("launch.exe"), b"stable").unwrap();
    fs::write(
        app.join("launch.json"),
        format!("{{\"exe\":\"bin/{id}.exe\"}}"),
    )
    .unwrap();
    fs::write(
        app.join("current.json"),
        format!(
            "{{\"format\":\"app-current-v1\",\"release\":\"{}\"}}",
            release.to_string().repeat(64)
        ),
    )
    .unwrap();
    app
}

#[test]
fn default_hotkey_is_ctrl_space_and_reserved_search_hotkeys_are_refused() {
    let config = Config::default().normalized().unwrap();
    assert_eq!(config.hotkey, "Ctrl+Space");
    let hotkey = Hotkey::parse("control + space").unwrap();
    assert_eq!(hotkey.modifiers, MOD_CONTROL);
    assert_eq!(hotkey.key, VK_SPACE);
    assert_eq!(hotkey.label(), "Ctrl+Space");
    assert!(Hotkey::parse("Alt+Space").is_err());
    assert!(Hotkey::parse("Ctrl+Alt+Space").is_err());
    assert!(Hotkey::parse("Space").is_err());
    assert!(Hotkey::parse("Ctrl+Shift+Alt+K").is_ok());
    assert!(Hotkey::parse("Ctrl+Ctrl+K").is_err());
    assert!(Hotkey::parse("Ctrl+K+L").is_err());
    assert_eq!(Hotkey::parse("Alt+F6").unwrap().modifiers, MOD_ALT);
}

#[test]
fn config_is_bounded_and_unknown_fields_are_refused() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("config.json");
    fs::write(
        &path,
        r#"{"hotkey":"Alt+K","recent_limit":900,"result_limit":0,"grid_limit":0,"scan_budget_ms":1}"#,
    )
    .unwrap();
    let config = Config::load(&path).unwrap();
    assert_eq!(config.hotkey, "Alt+K");
    assert_eq!(config.recent_limit, 32);
    assert_eq!(config.result_limit, 1);
    assert_eq!(config.grid_limit, 1);
    assert_eq!(config.scan_budget_ms, 50);
    fs::write(&path, r#"{"telemetry":true}"#).unwrap();
    assert!(Config::load(&path).is_err());
    fs::write(&path, vec![b' '; 16_385]).unwrap();
    assert!(Config::load(&path).is_err());
    assert_eq!(
        Config::load(&dir.path().join("missing.json")).unwrap(),
        Config::default()
    );
}

#[test]
fn jarvis_config_is_default_off_and_validates_roots() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("config.json");
    let config = Config::load(&path).unwrap();
    assert!(config.jarvis_allow_roots.is_empty());
    assert!(!config.jarvis_enable_write);
    assert!(!config.jarvis_enable_launch);

    fs::write(&path, r#"{"jarvis_allow_roots":["relative"]}"#).unwrap();
    assert!(Config::load(&path).is_err());
    let roots = (0..17)
        .map(|index| std::env::temp_dir().join(format!("launcher-root-{index}")))
        .collect::<Vec<_>>();
    fs::write(
        &path,
        serde_json::to_vec(&serde_json::json!({ "jarvis_allow_roots": roots })).unwrap(),
    )
    .unwrap();
    assert!(Config::load(&path).is_err());

    let root = std::env::temp_dir();
    fs::write(
        &path,
        serde_json::to_vec(&serde_json::json!({
            "jarvis_allow_roots": [root.join("b"), root.join("a"), root.join("a")],
            "jarvis_enable_write": true,
        }))
        .unwrap(),
    )
    .unwrap();
    let config = Config::load(&path).unwrap();
    assert_eq!(
        config.jarvis_allow_roots,
        vec![root.join("a"), root.join("b")]
    );
    assert!(config.jarvis_enable_write);
    assert!(!config.jarvis_enable_launch);
}

#[test]
fn fuzzy_matching_supports_subsequences_keywords_and_exact_ranking() {
    let launcher = item("launcher", "Launcher", Path::new("launcher.exe"))
        .with_keywords(vec!["start".to_string(), "apps".to_string()]);
    let exact = item("exact", "launch", Path::new("exact.exe"));
    assert!(score_item(&launcher, "lchr").is_some());
    assert!(score_item(&launcher, "start apps").is_some());
    assert!(score_item(&launcher, "missing").is_none());
    assert!(score_item(&exact, "launch").unwrap() > score_item(&launcher, "launch").unwrap());
}

#[test]
fn setup_discovery_uses_stable_launcher_and_classifies_special_apps() {
    let dir = TempDir::new().unwrap();
    let jarvis = write_setup_app(dir.path(), "jarvis", 'a');
    write_setup_app(dir.path(), "workspaces", 'b');
    write_setup_app(dir.path(), "explorer", 'c');
    fs::create_dir_all(dir.path().join("broken")).unwrap();
    fs::write(dir.path().join("broken/launch.exe"), b"broken").unwrap();
    fs::create_dir_all(dir.path().join("INVALID")).unwrap();

    let items = installed_apps(dir.path());
    assert_eq!(items.len(), 3);
    let jarvis_item = items
        .iter()
        .find(|item| item.id == "lyfeos:jarvis")
        .unwrap();
    assert_eq!(jarvis_item.title, "JARVIS");
    assert_eq!(jarvis_item.kind, ItemKind::Jarvis);
    assert_eq!(
        jarvis_item.target.path().map(Path::to_path_buf),
        Some(jarvis.join("launch.exe"))
    );
    assert!(items.iter().any(|item| item.kind == ItemKind::Workspace));

    write_setup_app(dir.path(), "jarvis", 'd');
    let resolved = setup_launcher::resolve(&jarvis).unwrap();
    assert!(resolved.to_string_lossy().contains(&"d".repeat(64)));
    let after_update = installed_apps(dir.path());
    assert_eq!(
        after_update
            .iter()
            .find(|item| item.id == "lyfeos:jarvis")
            .unwrap()
            .target
            .path()
            .map(Path::to_path_buf),
        Some(jarvis.join("launch.exe"))
    );
}

#[test]
fn recents_are_persistent_bounded_and_deduplicated() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("recents.json");
    let first = item("one", "One", Path::new("one.exe"));
    let second = item("two", "Two", Path::new("two.exe"));
    let third = item("three", "Three", Path::new("three.exe"));
    let mut store = RecentStore::load(path.clone(), 2);
    store.record(&first).unwrap();
    store.record(&second).unwrap();
    store.record(&first).unwrap();
    store.record(&third).unwrap();
    assert_eq!(
        store
            .items()
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        ["three", "one"]
    );

    let loaded = RecentStore::load(path.clone(), 2);
    assert_eq!(loaded.items(), store.items());
    fs::write(&path, b"not json").unwrap();
    assert!(RecentStore::load(path.clone(), 2).items().is_empty());
    fs::write(&path, vec![b' '; 65_537]).unwrap();
    assert!(RecentStore::load(path, 2).items().is_empty());
}

#[test]
fn recents_ignore_action_entries_when_loading() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("recents.json");
    let visible = item("one", "One", Path::new("one.exe"));
    let note = Item::inline("action:note:create", "Note", "Private", ItemKind::Note).with_target(
        LaunchTarget::Note {
            title: "Private".to_string(),
            text: "do not load this text".to_string(),
        },
    );
    let screenshot = item(
        "action:screenshot",
        "Screenshot",
        Path::new("screenshot.exe"),
    );
    let bytes = serde_json::to_vec(&serde_json::json!({
        "format": "launcher-recents-v1",
        "items": [note, screenshot, visible.clone()],
    }))
    .unwrap();
    fs::write(&path, bytes).unwrap();
    let loaded = RecentStore::load(path, 8);
    assert_eq!(loaded.items(), &[visible]);
}

#[test]
fn home_puts_existing_recents_first_and_query_combines_provider_and_setup_apps() {
    let dir = TempDir::new().unwrap();
    let install = dir.path().join("installed");
    fs::create_dir_all(&install).unwrap();
    write_setup_app(&install, "explorer", 'a');
    let recent_path = dir.path().join("recent.txt");
    let app_path = dir.path().join("alpha.exe");
    let other_path = dir.path().join("other.exe");
    fs::write(&recent_path, b"recent").unwrap();
    fs::write(&app_path, b"app").unwrap();
    fs::write(&other_path, b"other").unwrap();
    let recent = Item::new(
        "file:recent",
        "Recent notes",
        "File",
        ItemKind::File,
        recent_path.clone(),
    );
    let alpha = item("app:alpha", "Alpha", &app_path);
    let other = item("app:other", "Other", &other_path);
    let mut alps = item("file:alps", "Alps.md", &other_path);
    alps.kind = ItemKind::File;
    let include_files = Rc::new(Cell::new(false));
    let search = FakeSearch {
        apps: vec![other.clone(), alpha.clone()],
        hits: vec![
            RankedItem::new(alpha.clone(), 100),
            RankedItem::new(alps, 900),
        ],
        include_files: include_files.clone(),
    };
    let mut recents = RecentStore::load(dir.path().join("recents.json"), 8);
    recents.record(&recent).unwrap();
    recents.record(&alpha).unwrap();
    let config = Config {
        recent_limit: 2,
        result_limit: 10,
        grid_limit: 10,
        ..Config::default()
    }
    .normalized()
    .unwrap();
    let mut launcher = Launcher::new(search, install, recents, config);

    let home = launcher.home();
    assert_eq!(home[0].id, alpha.id);
    assert_eq!(home[1].id, recent.id);
    assert!(home.iter().any(|item| item.id == "lyfeos:explorer"));
    let results = launcher.query("explorer");
    assert!(include_files.get());
    assert_eq!(results[0].id, "lyfeos:explorer");
    assert!(results.iter().any(|item| item.id == alpha.id));

    // An app whose name you are typing goes before a better scored file.
    let results = launcher.query("alp");
    assert_eq!(results[0].id, alpha.id);

    fs::remove_file(recent_path).unwrap();
    assert!(!launcher.home().iter().any(|item| item.id == "file:recent"));
    launcher.clear_recents().unwrap();
    assert!(launcher
        .home()
        .iter()
        .all(|item| item.id != alpha.id || item.kind == ItemKind::WindowsApp));
}

#[test]
fn items_show_the_logo_of_their_app() {
    let mut mail = item("lyfeos:mail", "Mail", Path::new("launch.exe"));
    assert_eq!(mail.logo(), IconKind::App);
    mail.kind = ItemKind::LyfeOsApp;
    assert_eq!(mail.logo(), IconKind::Mail);
    mail.id = "lyfeos:not-drawn-yet".into();
    assert_eq!(mail.logo(), IconKind::LyfeOs);
}

#[test]
fn setup_discovery_ignores_symlinked_launchers() {
    let dir = TempDir::new().unwrap();
    let app = write_setup_app(dir.path(), "explorer", 'a');
    let stable = app.join("launch.exe");
    fs::remove_file(&stable).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(app.join("releases"), &stable).unwrap();
    #[cfg(not(unix))]
    fs::write(&stable, b"stable").unwrap();
    #[cfg(unix)]
    assert!(installed_apps(dir.path()).is_empty());
}

#[test]
fn zero_recent_limit_disables_recording() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("recents.json");
    let mut store = RecentStore::load(path.clone(), 0);
    store
        .record(&item("one", "One", Path::new("one.exe")))
        .unwrap();
    assert!(store.items().is_empty());
    assert!(!path.exists());
}

#[test]
fn fake_provider_can_disable_file_search() {
    let dir = TempDir::new().unwrap();
    let include_files = Rc::new(Cell::new(true));
    let search = FakeSearch {
        apps: Vec::new(),
        hits: Vec::new(),
        include_files: include_files.clone(),
    };
    let config = Config {
        file_search: false,
        ..Config::default()
    };
    let mut launcher = Launcher::new(
        search,
        PathBuf::from(dir.path()),
        RecentStore::load(dir.path().join("recents.json"), 8),
        config,
    );
    assert!(launcher.query("anything").is_empty());
    assert!(!include_files.get());
}

#[test]
fn today_provider_adds_typed_event_and_alarm_results_to_home_and_query() {
    let dir = TempDir::new().unwrap();
    let launch = dir.path().join("daily-launch.exe");
    fs::write(&launch, b"stable").unwrap();
    let event = Item::new(
        "daily-event:1",
        "Planning",
        "Event · 09:00",
        ItemKind::CalendarEvent,
        launch.clone(),
    )
    .with_keywords(vec!["daily".into(), "calendar".into()]);
    let alarm = Item::new(
        "daily-alarm:2",
        "Stretch",
        "Alarm · 17:00 · pending",
        ItemKind::Alarm,
        launch,
    )
    .with_keywords(vec!["daily".into(), "alarm".into()]);
    let search = FakeSearch {
        apps: Vec::new(),
        hits: Vec::new(),
        include_files: Rc::new(Cell::new(false)),
    };
    let mut launcher = Launcher::new(
        search,
        dir.path().join("installed"),
        RecentStore::load(dir.path().join("recents.json"), 8),
        Config::default(),
    )
    .with_today_provider(FakeToday {
        items: vec![event.clone(), alarm.clone()],
    });

    let home = launcher.home();
    assert_eq!(home.len(), 2);
    assert_eq!(home[0].kind, ItemKind::CalendarEvent);
    assert_eq!(home[1].kind, ItemKind::Alarm);
    assert_eq!(home[0].target.path(), event.target.path());
    let results = launcher.query("planning");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].id, event.id);
    let results = launcher.query("alarm");
    assert!(results.iter().any(|item| item.id == alarm.id));
    assert!(launcher.query("unrelated").is_empty());
}

#[cfg(feature = "daily-adapter")]
#[test]
fn daily_adapter_maps_real_files_and_reports_errors_without_hiding_launcher() {
    use daily_core::app::Config as DailyConfig;
    use daily_core::calendar::{datetime_from_ms, resolve_local, Calendar, Event, EventTime};
    use daily_core::clock::Clock;
    use daily_core::time::{system_now, system_zone};
    use launcher_core::daily::DailyTodayProvider;

    let dir = TempDir::new().unwrap();
    let config = DailyConfig {
        data_dir: dir.path().join("data"),
        notes_root: dir.path().join("notes"),
    };
    let event_launch = dir.path().join("calendar-launch.exe");
    let alarm_launch = dir.path().join("clock-launch.exe");
    fs::write(&event_launch, b"stable").unwrap();
    fs::write(&alarm_launch, b"stable").unwrap();
    let now = system_now();
    let timezone = system_zone().unwrap();
    let current = datetime_from_ms(now.unix_ms).unwrap();
    let date = current.with_timezone(&timezone).date_naive();
    let start = date.and_hms_opt(12, 0, 0).unwrap();
    let end = date.and_hms_opt(13, 0, 0).unwrap();
    let mut calendar = Calendar::open(config.calendar_root(), config.reminder_path()).unwrap();
    calendar
        .add_event(
            Event::new(
                "adapter-event",
                "Adapter event",
                EventTime::Local(start, timezone),
                EventTime::Local(end, timezone),
            ),
            current,
        )
        .unwrap();
    let alarm_time = resolve_local(start, timezone).unwrap().timestamp_millis() as u64;
    let mut clock = Clock::default();
    if alarm_time > now.unix_ms {
        clock.add_alarm("Adapter alarm", alarm_time, now).unwrap();
        clock.save(&config.clock_path()).unwrap();
    }

    let mut provider = DailyTodayProvider::with_launch_paths(
        config.clone(),
        event_launch.clone(),
        alarm_launch.clone(),
    );
    let items = provider.today();
    let event_id = format!(
        "daily-event:adapter-event:{}",
        resolve_local(start, timezone).unwrap().timestamp_millis()
    );
    assert!(items.iter().any(|item| {
        item.id == event_id
            && item.kind == ItemKind::CalendarEvent
            && item.target.path() == Some(event_launch.as_path())
    }));
    if alarm_time > now.unix_ms {
        assert!(items.iter().any(|item| {
            item.kind == ItemKind::Alarm && item.target.path() == Some(alarm_launch.as_path())
        }));
    }

    fs::write(config.reminder_path(), b"not json").unwrap();
    let items = provider.today();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, "daily:error");
    assert!(items[0].subtitle.contains("calendar"));
}

#[test]
fn setups_are_found_by_name_when_workspaces_is_installed() {
    let dir = TempDir::new().unwrap();
    let (install, setups) = (dir.path().join("installed"), dir.path().join("setups"));
    fs::create_dir_all(&setups).unwrap();
    let setup = r#"
        name = "Coding"
        monitors = [{ id = "m1", device_path = "x", layout = { kind = "grid", columns = 1, rows = 1, gap = 0 } }]
    "#;
    fs::write(setups.join("a.toml"), setup).unwrap();
    let recents = RecentStore::load(dir.path().join("recents.json"), 10);
    let mut launcher = Launcher::new(
        FakeSearch {
            apps: Vec::new(),
            hits: Vec::new(),
            include_files: Rc::new(Cell::new(false)),
        },
        install.clone(),
        recents,
        Config::default(),
    )
    .with_setups_folder(setups);
    let targets = |launcher: &mut Launcher<FakeSearch>| -> Vec<LaunchTarget> {
        let items = launcher.query("codi");
        items.into_iter().map(|item| item.target).collect()
    };
    assert!(targets(&mut launcher).is_empty());
    write_setup_app(&install, "workspaces", 'a');
    assert_eq!(
        targets(&mut launcher),
        [LaunchTarget::OpenSetup("Coding".into())]
    );
}

#[test]
fn our_app_goes_before_the_one_of_windows() {
    let dir = TempDir::new().unwrap();
    let install = dir.path().join("installed");
    write_setup_app(&install, "calculator", 'a');
    let theirs = item(
        "app:theirs",
        "Calculator",
        &dir.path().join("Calculator.lnk"),
    );
    let hits = vec![RankedItem::new(theirs.clone(), 694)];
    let mut recents = RecentStore::load(dir.path().join("recents.json"), 10);
    recents.record(&theirs).unwrap();
    let mut launcher = Launcher::new(
        FakeSearch {
            apps: vec![theirs],
            hits,
            include_files: Rc::new(Cell::new(false)),
        },
        install,
        recents,
        Config::default(),
    );
    let items = launcher.query("calc");
    let ids: Vec<_> = items.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(ids, ["lyfeos:calculator", "app:theirs"]);
}

#[test]
fn an_app_of_ours_is_listed_once() {
    let dir = TempDir::new().unwrap();
    let install = dir.path().join("installed");
    write_setup_app(&install, "archive", 'a');
    let menu = dir.path().join("Programs");
    let ours = item("app:ours", "Archive", &menu.join("LyfeOS/Archive.lnk"));
    // Another maker's app with the same name stays.
    let other = item("app:other", "Archive", &menu.join("Other/Archive.lnk"));
    let mut launcher = Launcher::new(
        FakeSearch {
            apps: vec![ours.clone(), other.clone()],
            hits: vec![RankedItem::new(ours, 900), RankedItem::new(other, 800)],
            include_files: Rc::new(Cell::new(false)),
        },
        install,
        RecentStore::load(dir.path().join("recents.json"), 10),
        Config::default(),
    );
    for items in [launcher.home(), launcher.query("archive")] {
        let mut ids: Vec<_> = items.iter().map(|item| item.id.as_str()).collect();
        ids.sort_unstable();
        assert_eq!(ids, ["app:other", "lyfeos:archive"]);
    }
}
