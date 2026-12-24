use daily_core::app::{Config as DailyConfig, Daily};
use daily_core::clock::ClockNow;
use jarvis_core::adapters::mock::{MockMonitorPort, MockSearchPort, RecordingLauncher};
use jarvis_core::tools::ToolAdapters;
use jarvis_core::{JarvisCore, PermissionPolicy};
use launcher_core::actions::CoreActions;
use launcher_core::{
    ActionBackend, Activation, Config, Item, ItemKind, JarvisTurn, LaunchTarget, Launcher,
    RankedItem, RecentStore, SearchProvider,
};
use notifications_core::settings::default_config;
use notifications_core::{
    FakeBackend, FixedActivity, FixedPresence, Notifier, PolicyState, SystemPresence,
};
use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use tempfile::TempDir;

#[derive(Default)]
struct StubSearch {
    hits: Vec<RankedItem>,
}

impl SearchProvider for StubSearch {
    fn apps(&mut self) -> Vec<Item> {
        Vec::new()
    }

    fn search(&mut self, _query: &str, _limit: usize, _include_files: bool) -> Vec<RankedItem> {
        self.hits.clone()
    }
}

#[derive(Default)]
struct FakeState {
    calls: Vec<String>,
}

struct FakeActions(Rc<RefCell<FakeState>>);

impl ActionBackend for FakeActions {
    fn start_timer(
        &mut self,
        label: &str,
        _duration_ms: u64,
        _now: ClockNow,
    ) -> Result<(), String> {
        self.0.borrow_mut().calls.push(format!("timer:{label}"));
        Err("unexpected fake timer".to_string())
    }

    fn create_note(&mut self, title: &str, _text: &str, _now: ClockNow) -> Result<String, String> {
        self.0.borrow_mut().calls.push(format!("note:{title}"));
        Err("unexpected fake note".to_string())
    }

    fn create_event(&mut self, text: &str, _now: ClockNow) -> Result<String, String> {
        self.0.borrow_mut().calls.push(format!("event:{text}"));
        Ok("Added".to_string())
    }

    fn ask_jarvis(&mut self, prompt: &str) -> Result<JarvisTurn, String> {
        self.0.borrow_mut().calls.push(format!("ask:{prompt}"));
        Err("unexpected fake JARVIS call".to_string())
    }

    fn confirm_jarvis(&mut self, id: &str, _approve: bool) -> Result<JarvisTurn, String> {
        self.0.borrow_mut().calls.push(format!("confirm:{id}"));
        Err("unexpected fake JARVIS confirmation".to_string())
    }
}

fn now() -> ClockNow {
    ClockNow {
        unix_ms: 1_000_000,
        local_minute: 12 * 60,
    }
}

fn notifier() -> Notifier<FakeBackend> {
    Notifier::new(
        default_config(),
        FakeBackend::default(),
        Box::new(FixedActivity(PolicyState::Normal)),
        Box::new(FixedPresence(SystemPresence::Available)),
    )
}

fn daily(root: &Path) -> Daily<FakeBackend> {
    Daily::load(
        DailyConfig {
            data_dir: root.join("data"),
            notes_root: root.join("notes"),
        },
        notifier(),
    )
    .unwrap()
}

fn launcher<A: ActionBackend + 'static>(
    search: StubSearch,
    root: &Path,
    install_root: &Path,
    actions: A,
) -> Launcher<StubSearch> {
    Launcher::new(
        search,
        install_root.to_path_buf(),
        RecentStore::load(root.join("recents.json"), 8),
        Config::default(),
    )
    .with_actions(Box::new(actions))
}

fn core_launcher(root: &Path, install_root: &Path, core: JarvisCore) -> Launcher<StubSearch> {
    launcher(
        StubSearch::default(),
        root,
        install_root,
        CoreActions::new(daily(&root.join("daily")), core),
    )
}

fn jarvis_core(root: &Path, write: bool, launch: bool) -> (JarvisCore, Arc<Mutex<Vec<PathBuf>>>) {
    let recorder = RecordingLauncher::default();
    let calls = recorder.calls();
    let adapters = ToolAdapters::new(
        Arc::new(MockSearchPort::new(Vec::new())),
        Arc::new(MockMonitorPort),
        Arc::new(recorder),
    );
    let mut policy = PermissionPolicy::default();
    policy.allow_root(root.to_path_buf());
    policy.set_write_enabled(write);
    policy.set_launch_enabled(launch);
    let core = JarvisCore::builder()
        .with_policy(policy)
        .with_adapters(adapters)
        .build()
        .unwrap();
    (core, calls)
}

fn write_setup_app(root: &Path, id: &str) -> PathBuf {
    let app = root.join(id);
    let release = "a".repeat(64);
    let exe = app
        .join("releases")
        .join(&release)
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
        format!("{{\"format\":\"app-current-v1\",\"release\":\"{release}\"}}"),
    )
    .unwrap();
    app
}

fn confirm_target(item: &Item) -> (&str, bool) {
    match &item.target {
        LaunchTarget::JarvisConfirm { id, approve } => (id, *approve),
        other => panic!("expected JARVIS confirmation, got {other:?}"),
    }
}

#[test]
fn calculator_answers_inline_and_precedes_normal_results() {
    let dir = TempDir::new().unwrap();
    let state = Rc::new(RefCell::new(FakeState::default()));
    let ordinary = Item::new(
        "app:ordinary",
        "ordinary result",
        "must not replace a quick action",
        ItemKind::WindowsApp,
        dir.path().join("ordinary.exe"),
    );
    let search = StubSearch {
        hits: vec![RankedItem::new(ordinary, 1_000)],
    };
    let mut launcher = launcher(
        search,
        dir.path(),
        &dir.path().join("installed"),
        FakeActions(Rc::clone(&state)),
    );

    let answer = launcher.query("2+2").remove(0);
    assert_eq!(answer.title, "= 4");
    assert_eq!(answer.kind, ItemKind::Calculator);
    assert_eq!(answer.target, LaunchTarget::Inline);
    // Enter on an answer copies it.
    assert_eq!(
        launcher.activate(&answer, now()).unwrap(),
        Activation::Copy("4".into())
    );
    assert_eq!(launcher.query("3,5+2").remove(0).title, "= 5.5");
    // A thousand to some and one to others: no answer beats a wrong one.
    assert!(launcher
        .query("1,000*2")
        .iter()
        .all(|item| item.kind != ItemKind::Calculator));
    assert_eq!(launcher.query("max(1,5)").remove(0).title, "= 5");
    // A note is first, but a file with that name stays in reach.
    let note = launcher.query("note de frais");
    assert_eq!(note[0].kind, ItemKind::Note);
    assert_eq!(note[1].title, "ordinary result");
    assert_eq!(launcher.query("2^3").remove(0).title, "= 8");
    assert_eq!(launcher.query("sqrt(9)").remove(0).title, "= 3");
    assert_eq!(launcher.query("5 km in m").remove(0).title, "= 5000 m");
    assert_eq!(
        launcher.query("5 songs in may").remove(0).id,
        "app:ordinary"
    );
    assert_eq!(launcher.query("sci sqrt(9)").remove(0).title, "= 3");
    assert_eq!(
        launcher.query("calc 1/0").remove(0).title,
        "Calculator error"
    );
    // Only the word: a search, not a sum.
    assert_eq!(launcher.query("calc").remove(0).id, "app:ordinary");
    assert_eq!(launcher.query("2").remove(0).id, "app:ordinary");
    launcher.record_activation(&answer).unwrap();
    assert!(!dir.path().join("recents.json").exists());
    assert!(state.borrow().calls.is_empty());
}

#[test]
fn timer_requires_clock_then_persists_and_returns_its_stable_launcher() {
    let dir = TempDir::new().unwrap();
    let install = dir.path().join("installed");
    let daily_root = dir.path().join("daily");
    let mut launcher = launcher(
        StubSearch::default(),
        dir.path(),
        &install,
        CoreActions::new(daily(&daily_root), JarvisCore::builder().build().unwrap()),
    );

    let item = launcher.query("timer 10m tea").remove(0);
    let error = launcher.activate(&item, now()).unwrap_err();
    assert!(error.contains("no timer was created"));
    assert!(!daily_root.join("data/clock.json").exists());

    let clock_app = write_setup_app(&install, "clock");
    let item = launcher.query("timer 10m tea").remove(0);
    assert_eq!(
        launcher.activate(&item, now()).unwrap(),
        Activation::OpenDaily(clock_app.join("launch.exe"))
    );
    let loaded = daily(&daily_root);
    assert_eq!(loaded.clock().timers().len(), 1);
    assert_eq!(loaded.clock().timers()[0].label, "tea");
    assert_eq!(loaded.clock().timers()[0].duration_ms, 600_000);
    assert_eq!(loaded.clock().timers()[0].ends_at_ms, Some(1_600_000));
    launcher.record_activation(&item).unwrap();
    assert!(!dir.path().join("recents.json").exists());
}

#[test]
fn note_uses_shared_storage_and_keeps_text_out_of_recents() {
    let dir = TempDir::new().unwrap();
    let daily_root = dir.path().join("daily");
    let mut launcher = launcher(
        StubSearch::default(),
        dir.path(),
        &dir.path().join("installed"),
        CoreActions::new(daily(&daily_root), JarvisCore::builder().build().unwrap()),
    );

    let item = launcher.query("note Buy milk").remove(0);
    let Activation::Results(results) = launcher.activate(&item, now()).unwrap() else {
        panic!("note creation should return an inline result");
    };
    assert_eq!(results.len(), 1);
    assert!(results[0].title.contains("Buy milk.md"));
    assert_eq!(
        fs::read_to_string(daily_root.join("notes/Buy milk.md")).unwrap(),
        "Buy milk"
    );
    launcher.record_activation(&item).unwrap();
    launcher.record_activation(&results[0]).unwrap();
    assert!(!dir.path().join("recents.json").exists());
}

#[test]
fn shot_targets_screenshot_setup_host_without_capturing() {
    let dir = TempDir::new().unwrap();
    let install = dir.path().join("installed");
    let state = Rc::new(RefCell::new(FakeState::default()));
    let mut launcher = launcher(
        StubSearch::default(),
        dir.path(),
        &install,
        FakeActions(Rc::clone(&state)),
    );

    let missing = launcher.query("shot").remove(0);
    assert_eq!(missing.target, LaunchTarget::Inline);
    assert!(missing.title.contains("not installed"));
    let screenshot = write_setup_app(&install, "screenshot");
    let item = launcher.query("shot").remove(0);
    assert_eq!(item.kind, ItemKind::Screenshot);
    assert_eq!(
        launcher.activate(&item, now()).unwrap(),
        Activation::OpenPath(screenshot.join("launch.exe"))
    );
    launcher.record_activation(&item).unwrap();
    assert!(!dir.path().join("recents.json").exists());
    assert!(state.borrow().calls.is_empty());
}

#[test]
fn jarvis_approval_uses_core_pending_id_and_cannot_be_replayed() {
    let dir = TempDir::new().unwrap();
    let allowed = dir.path().join("allowed");
    fs::create_dir_all(&allowed).unwrap();
    let target = allowed.join("new-folder");
    let (core, _) = jarvis_core(&allowed, true, false);
    let mut launcher = core_launcher(dir.path(), &dir.path().join("installed"), core);

    let ask = launcher
        .query(&format!("ask JARVIS: create folder {}", target.display()))
        .remove(0);
    assert!(!target.exists());
    let Activation::Results(pending) = launcher.activate(&ask, now()).unwrap() else {
        panic!("JARVIS should return inline turns");
    };
    assert_eq!(pending.len(), 3);
    assert_eq!(pending[0].subtitle, "ConfirmationRequired");
    let (pending_id, approve) = confirm_target(&pending[1]);
    assert!(approve);
    assert_eq!(confirm_target(&pending[2]), (pending_id, false));
    assert!(!target.exists());

    let wrong = Item::inline("wrong", "wrong", "wrong", ItemKind::Jarvis).with_target(
        LaunchTarget::JarvisConfirm {
            id: "wrong".to_string(),
            approve: true,
        },
    );
    assert!(launcher.activate(&wrong, now()).is_err());
    assert!(!target.exists());

    let yes = launcher.query("yes").remove(0);
    assert_eq!(confirm_target(&yes), (pending_id, true));
    let Activation::Results(completed) = launcher.activate(&yes, now()).unwrap() else {
        panic!("approval should return an inline turn");
    };
    assert_eq!(completed[0].subtitle, "Completed");
    assert!(target.is_dir());
    assert!(launcher.activate(&yes, now()).is_err());
    launcher.record_activation(&ask).unwrap();
    launcher.record_activation(&yes).unwrap();
    assert!(!dir.path().join("recents.json").exists());
}

#[test]
fn jarvis_denial_and_default_launch_policy_do_not_execute() {
    let dir = TempDir::new().unwrap();
    let allowed = dir.path().join("allowed");
    fs::create_dir_all(&allowed).unwrap();
    let target = allowed.join("denied-folder");
    let (core, _) = jarvis_core(&allowed, true, false);
    let mut launcher = core_launcher(dir.path(), &dir.path().join("installed"), core);
    let ask = launcher
        .query(&format!("ask JARVIS: create folder {}", target.display()))
        .remove(0);
    let Activation::Results(pending) = launcher.activate(&ask, now()).unwrap() else {
        panic!("JARVIS should return inline turns");
    };
    let (pending_id, _) = confirm_target(&pending[1]);
    let no = launcher.query("non").remove(0);
    assert_eq!(confirm_target(&no), (pending_id, false));
    let Activation::Results(denied) = launcher.activate(&no, now()).unwrap() else {
        panic!("denial should return an inline turn");
    };
    assert_eq!(denied[0].subtitle, "Refused");
    assert!(!target.exists());

    let file = allowed.join("file.txt");
    fs::write(&file, b"contents").unwrap();
    let (core, calls) = jarvis_core(&allowed, false, false);
    let mut launcher = core_launcher(dir.path(), &dir.path().join("installed"), core);
    let ask = launcher
        .query(&format!("ask JARVIS: open {}", file.display()))
        .remove(0);
    assert!(launcher.activate(&ask, now()).is_err());
    assert!(calls.lock().unwrap().is_empty());
    let config = Config::default();
    assert!(config.jarvis_allow_roots.is_empty());
    assert!(!config.jarvis_enable_write);
    assert!(!config.jarvis_enable_launch);
}

#[test]
fn a_typed_event_is_offered_then_saved_to_the_calendar() {
    let dir = TempDir::new().unwrap();
    let hit = Item::new(
        "file",
        "dentist.pdf",
        "",
        ItemKind::File,
        dir.path().join("dentist.pdf"),
    );
    let search = || StubSearch {
        hits: vec![RankedItem::new(hit.clone(), 10)],
    };
    let daily_root = dir.path().join("daily");
    let actions = CoreActions::new(daily(&daily_root), JarvisCore::builder().build().unwrap());
    let mut launcher = launcher(search(), dir.path(), dir.path(), actions);

    // A day alone could be a file search, so Enter must still open the file.
    let items = launcher.query("dentist tomorrow");
    assert_eq!(items[0].id, "file");
    assert_eq!(items[1].title, "Add “dentist”");
    assert_eq!(launcher.query("dentist").len(), 1);

    let item = launcher.query("dentist tomorrow 3pm").remove(0);
    assert!(item.subtitle.contains("15:00 to 16:00"));
    let Activation::Results(results) = launcher.activate(&item, now()).unwrap() else {
        panic!("expected a result row");
    };
    assert!(results[0].title.starts_with("Added “dentist” · "));
    let events = fs::read_dir(daily_root.join("data/calendar/events")).unwrap();
    assert_eq!(events.count(), 1);
}
