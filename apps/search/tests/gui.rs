//! End-to-end GUI tests: spawn the real launcher executable, drive it through a
//! scripted scenario (posted input through the actual WndProc, real edit and
//! owner-drawn listbox), and assert on its typed state dump and screenshots.

mod common;

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use common::FakeServer;

/// GUI tests are serialized so timings and focus transitions stay stable.
static GUI_LOCK: Mutex<()> = Mutex::new(());

/// Acquire the serialization lock. The lock guards only ordering, not data,
/// so a test that panics while holding it must not poison every later test:
/// recover the guard instead of propagating `PoisonError`.
fn gui_lock() -> std::sync::MutexGuard<'static, ()> {
    GUI_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

struct Workspace {
    dir: PathBuf,
}

impl Workspace {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "lyfe-search-gui-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self { dir }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.path(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

struct RunResult {
    code: Option<i32>,
    log: String,
}

fn run_app(workspace: &Workspace, config: &str, script: &str, args: &[String]) -> RunResult {
    let config_path = workspace.write("config.txt", config);
    let script_path = workspace.write("script.txt", script);
    let log_path = workspace.path("log.txt");
    let mut command = Command::new(env!("CARGO_BIN_EXE_lyfe-search"));
    command
        .arg("--hidden")
        .arg("--dry-run")
        .arg("--config")
        .arg(&config_path)
        .arg("--test-script")
        .arg(&script_path)
        .arg("--log")
        .arg(&log_path)
        .args(args)
        .env("LYFE_SEARCH_HISTORY", workspace.path("history.txt"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = command.spawn().expect("spawn lyfe-search");
    let started = Instant::now();
    let status = loop {
        match child.try_wait().unwrap() {
            Some(status) => break status,
            None if started.elapsed() > Duration::from_secs(30) => {
                let _ = child.kill();
                break child.wait().unwrap();
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    let log = std::fs::read_to_string(&log_path).unwrap_or_default();
    RunResult {
        code: status.code(),
        log,
    }
}

fn assert_passed(result: &RunResult) {
    assert_eq!(result.code, Some(0), "app exit code\n{}", result.log);
    assert!(result.log.contains("EXIT 0"), "missing EXIT 0\n{}", result.log);
    assert!(!result.log.contains("FAIL"), "script failures\n{}", result.log);
}

#[test]
fn keyboard_first_flow_with_real_controls() {
    let _guard = gui_lock();
    let workspace = Workspace::new("keyboard");
    let tree = workspace.path("tree");
    std::fs::create_dir_all(tree.join("photos")).unwrap();
    std::fs::write(tree.join("budget-report.pdf"), b"x").unwrap();
    std::fs::write(tree.join("quarterly.pdf"), b"x").unwrap();
    std::fs::write(tree.join("photos/cat.png"), b"x").unwrap();
    let shots = workspace.path("shots");
    let config = format!(
        "tray=0\nhide_on_blur=1\nshow_on_start=1\nrecent=0\nfile_roots={}\nscan_budget_ms=200\nresult_limit=40\n",
        tree.display()
    );
    let script = format!(
        r#"
wait 250
assert visible == false
assert count == 0
screenshot {shots}\01-empty.bmp
type display
wait 120
assert first.source == setting
assert first.section == Apps
waitfor selected.icon.tone == light 3000
assert duplicates == 0
assert sections contains Settings
assert count >= 1
key down
assert focus == list
screenshot {shots}\02-list.bmp
key tab
waitfor actions >= 1 1000
key right
screenshot {shots}\03-actions.bmp
key enter
wait 80
key esc
key esc
key esc
type quarterly.pdf
waitfor sections contains Best 2500
assert best == true
assert first.title == quarterly.pdf
assert first.source == file
assert first.path contains quarterly.pdf
assert duplicates == 0
screenshot {shots}\05-best.bmp
key esc
filter files
type budget
wait 300
assert count >= 1
assert file.source == scan
assert first.title contains budget
screenshot {shots}\04-files.bmp
quit
"#,
        shots = shots.display()
    );
    let result = run_app(&workspace, &config, &script, &[]);
    assert_passed(&result);
    for name in [
        "01-empty.bmp",
        "02-list.bmp",
        "03-actions.bmp",
        "04-files.bmp",
        "05-best.bmp",
    ] {
        let path = shots.join(name);
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        assert!(size > 10_000, "{name} was not rendered ({size} bytes)");
    }
}

#[test]
fn filters_answer_the_pointer() {
    let _guard = gui_lock();
    let workspace = Workspace::new("pointer");
    let shot = workspace.path("hover.bmp");
    let config = "tray=0\nhide_on_blur=0\nrecent=0\nfile_scan=0\n";
    // At 96 DPI the filter row spans y 74..102; x=153 is on "Settings".
    let script = format!(
        "wait 250\ntype display\nwait 150\nassert sections contains Apps\nclick 153 88\nwait 100\nassert sections startswith Settings\nassert focus == edit\nassert query == display\nhover 86 88\nhover 200 200\nscreenshot {}\nquit\n",
        shot.display()
    );
    let result = run_app(&workspace, config, &script, &["--dpi".into(), "96".into()]);
    assert_passed(&result);
}

#[test]
fn dark_theme_renders() {
    let _guard = gui_lock();
    let workspace = Workspace::new("dark");
    let shot = workspace.path("dark.bmp");
    let config = "tray=0\nhide_on_blur=0\nshow_on_start=1\nrecent=0\ntheme=dark\nscan_budget_ms=100\n";
    let script = format!(
        "wait 250\ntype display\nwait 150\nassert count >= 1\nscreenshot {}\nquit\n",
        shot.display()
    );
    let result = run_app(&workspace, config, &script, &[]);
    assert_passed(&result);
    let size = std::fs::metadata(&shot).map(|m| m.len()).unwrap_or(0);
    assert!(size > 10_000, "dark screenshot missing ({size} bytes)");
}

#[test]
fn real_t3_code_nightly_icon() {
    let shortcut = PathBuf::from(
        r"C:\Users\Nathan\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\T3 Code (Nightly).lnk",
    );
    if !shortcut.exists() {
        eprintln!("skipping: T3 Code Nightly is not installed on this machine");
        return;
    }
    let _guard = gui_lock();
    let workspace = Workspace::new("t3icon");
    let shot = workspace.path("t3-icon.bmp");
    let config = "tray=0\nhide_on_blur=0\nrecent=0\nscan_budget_ms=100\n";
    let script = format!(
        r#"
wait 250
type T3 Code Nightly
waitfor first.title contains T3 5000
waitfor first.icon == shell 5000
assert first.source == app
screenshot {shot}
quit
"#,
        shot = shot.display()
    );
    let result = run_app(&workspace, config, &script, &[]);
    assert_passed(&result);
    let size = std::fs::metadata(&shot).map(|m| m.len()).unwrap_or(0);
    assert!(size > 10_000, "T3 icon screenshot missing ({size} bytes)");
}

#[test]
fn dpi_scaling_renders_at_150_and_200_percent() {
    let _guard = gui_lock();
    let workspace = Workspace::new("dpi");
    let config = "tray=0\nhide_on_blur=0\nrecent=0\nscan_budget_ms=100\n";
    for (dpi, min_row_h) in [(150, 70), (200, 92)] {
        let shot = workspace.path(&format!("dpi-{dpi}.bmp"));
        let script = format!(
            r#"
wait 250
type display
wait 150
assert dpi == {dpi}
assert row.h >= {min_row_h}
assert count >= 1
screenshot {shot}
quit
"#,
            shot = shot.display()
        );
        let result = run_app(&workspace, config, &script, &["--dpi".to_string(), dpi.to_string()]);
        assert_passed(&result);
        let size = std::fs::metadata(&shot).map(|m| m.len()).unwrap_or(0);
        assert!(size > 10_000, "dpi {dpi} screenshot missing ({size} bytes)");
    }
}

#[test]
fn empty_query_history_and_clear() {
    let _guard = gui_lock();
    let workspace = Workspace::new("history");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    std::fs::write(
        workspace.path("history.txt"),
        format!(
            "q1\t3\t{now}\tdisplay\n\
             q1\t1\t{}\tnetwork\n\
             q1\t1\t{}\tterminal\n\
             v1\t4\t{now}\tapp\tapp:terminal\tTerminal\tApp\tpath\tC:\\Windows\\System32\\cmd.exe\n",
            now - 10,
            now - 20
        ),
    )
    .unwrap();
    let config = "tray=0\nhide_on_blur=0\nrecent=0\nscan_budget_ms=100\n";
    let shot = workspace.path("history.bmp");
    let script = format!(
        r#"
wait 250
assert visible == false
assert count == 3
assert first.source == search
assert first.title == display
assert selected.title == display
screenshot {shot}
key enter
wait 100
assert query == display
key esc
assert query ==
clearhistory
wait 100
assert count == 0
quit
"#,
        shot = shot.display()
    );
    let result = run_app(&workspace, config, &script, &[]);
    assert_passed(&result);
    let size = std::fs::metadata(&shot).map(|m| m.len()).unwrap_or(0);
    assert!(size > 10_000, "history screenshot missing ({size} bytes)");
}

#[test]
fn history_can_be_disabled_by_config() {
    let _guard = gui_lock();
    let workspace = Workspace::new("history-off");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    std::fs::write(
        workspace.path("history.txt"),
        format!("q1\t3\t{now}\tdisplay\n"),
    )
    .unwrap();
    let script = "wait 250\nassert count == 0\nquit\n";
    let result = run_app(
        &workspace,
        "tray=0\nhide_on_blur=0\nrecent=0\nhistory=0\nscan_budget_ms=100\n",
        script,
        &[],
    );
    assert_passed(&result);
}

#[test]
fn storage_feed_path_through_the_gui() {
    let _guard = gui_lock();
    let workspace = Workspace::new("storage");
    let target = workspace.path("docs").join("quarterly.pdf");
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(&target, b"x").unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let feed = workspace.path("feed.txt");
    std::fs::write(
        &feed,
        format!(
            "LYFE-STORAGE-FEED 1\ngeneration {now}\nentry f\t42\t0\t{}\n",
            target.display()
        ),
    )
    .unwrap();
    let config = format!(
        "tray=0\nhide_on_blur=0\nrecent=0\nstorage_feed={}\nstorage_max_age_hours=1\nscan_budget_ms=100\n",
        feed.display()
    );
    let script = r#"
wait 250
type quarterly
waitfor file.source == storage 3000
waitfor file.first.title contains quarterly 3000
assert duplicates == 0
quit
"#;
    let result = run_app(&workspace, &config, script, &[]);
    assert_passed(&result);
}

#[test]
fn everything_index_path_through_the_gui() {
    let _guard = gui_lock();
    let server = FakeServer::start();
    let workspace = Workspace::new("everything");
    let shots = workspace.path("shots");
    let config = "tray=0\nhide_on_blur=0\nshow_on_start=1\nrecent=0\nscan_budget_ms=200\n";
    let script = format!(
        r#"
wait 200
type report
waitfor file.source == everything 3000
waitfor file.first.title contains report 3000
screenshot {shots}\everything.bmp
quit
"#,
        shots = shots.display()
    );
    let result = run_app(
        &workspace,
        config,
        &script,
        &["--everything-hwnd".to_string(), server.hwnd().to_string()],
    );
    assert_passed(&result);
    let size = std::fs::metadata(shots.join("everything.bmp"))
        .map(|m| m.len())
        .unwrap_or(0);
    assert!(size > 10_000, "everything screenshot missing ({size} bytes)");
}

#[test]
fn deferred_hotkey_history_and_repeated_dismissal() {
    use search_core::{SearchConfig, SearchRequest, SearchService, Source};
    let _guard = gui_lock();
    let workspace = Workspace::new("deferred");
    let history = workspace.path("history.txt");
    workspace.write("FixtureLauncher.lnk", "");
    let mut config = SearchConfig::default();
    config.catalog.app_roots = vec![workspace.dir.clone()];
    config.catalog.include_path_apps = false;
    config.catalog.recent_dir = Some(workspace.dir.clone());
    config.catalog.history_path = Some(history.clone());
    config.catalog.include_history = true;
    config.catalog.include_recent = true;
    let mut service = SearchService::deferred(config.clone());
    assert!(service.search_local(&SearchRequest::new("")).is_empty());
    let app = service.search_local(&SearchRequest::new("FixtureLauncher"))
        .into_iter().find(|hit| hit.source() == Source::App).unwrap();
    // Activation records usage and returns an action. Never execute the action.
    for _ in 0..3 { let _ = service.activate(&app); }
    service.catalog_mut().record_query("fixture query");
    drop(service);
    let mut script = String::new();
    for _ in 0..6 {
        script.push_str("toggle\nassert visible == true\nassert count == 2\nassert first.source == search\nassert first.title == fixture query\nkey down\nkey down\nwaitfor selected.title == FixtureLauncher 2000\ntoggle\nassert visible == false\nassert count == 0\n");
    }
    script.push_str("toggle\nclearhistory\nassert count == 0\ntoggle\ntoggle\nassert count == 0\nquit\n");
    let result = run_app(&workspace, "history=1\nrecent=1\ntray=0\nhide_on_blur=0\n",
        &script, &["--no-everything".into()]);
    assert_passed(&result);
    assert_eq!(result.log.matches("CONTROLS ready").count(), 1);
    assert!(!result.log.contains("edit=0"));
    assert!(!result.log.contains("list=0"));
    assert_eq!(result.log.matches("DISMISSED idle").count(), 7);
    let reloaded = SearchService::deferred(config);
    assert!(reloaded.search_local(&SearchRequest::new("")).is_empty());
}

#[test]
fn deferred_script_first_empty_catalog_stays_empty() {
    let _guard = gui_lock();
    let workspace = Workspace::new("script-first");
    let script = "assert count == 0\nassert visible == false\nfilter apps\nfilter all\ntoggle\nassert count == 0\ntoggle\nassert count == 0\ntoggle\nassert visible == true\nassert count == 0\nquit\n";
    let result = run_app(&workspace, "history=1\nrecent=1\ntray=0\nhide_on_blur=0\n",
        script, &["--no-everything".into()]);
    assert_passed(&result);
    assert_eq!(result.log.matches("CONTROLS ready").count(), 1);
    assert_eq!(result.log.matches("HISTORY path=").count(), 1);
}

#[test]
fn poisoned_serialization_lock_does_not_cascade() {
    let _guard = gui_lock();
    // A mutex poisoned by a panicking holder must still be acquirable through
    // the tolerate-poisoning pattern gui_lock() uses, so one failed GUI test
    // never masks the real result of every test that runs after it.
    let mutex = Mutex::new(());
    let previous_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _held = mutex.lock().unwrap();
        panic!("simulated GUI test failure");
    }))
    .is_err();
    std::panic::set_hook(previous_hook);
    assert!(panicked, "the simulated failure should panic");
    assert!(mutex.lock().is_err(), "the mutex should now be poisoned");
    let _recovered = mutex.lock().unwrap_or_else(|e| e.into_inner());
}
