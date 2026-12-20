//! End-to-end headless keyboard-navigation test: spawn the real launcher
//! executable, drive it through a scripted scenario that exercises the full
//! keyboard model (focus transitions, selection movement, section-header
//! skipping, paging, action menu, escape ladder), and assert on its typed
//! state dump and an offscreen screenshot.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// GUI tests are serialized so timings and focus transitions stay stable.
static GUI_LOCK: Mutex<()> = Mutex::new(());

/// Acquire the serialization lock, recovering from poisoning so one panicking
/// test never cascades `PoisonError` into the tests that run after it.
fn gui_lock() -> std::sync::MutexGuard<'static, ()> {
    GUI_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

struct Workspace {
    dir: PathBuf,
}

impl Workspace {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "lyfe-search-gui-nav-{tag}-{}",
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
fn keyboard_navigation_end_to_end() {
    let _guard = gui_lock();
    let workspace = Workspace::new("navigation");

    // Build a small file tree so file_roots has real content to scan.
    // File names deliberately do NOT match the query "display" so async file
    // search results never shift the selection during keyboard navigation.
    let tree = workspace.path("tree");
    std::fs::create_dir_all(tree.join("docs")).unwrap();
    std::fs::write(tree.join("alpha-notes.txt"), b"x").unwrap();
    std::fs::write(tree.join("docs/beta-guide.md"), b"x").unwrap();
    std::fs::write(tree.join("docs/gamma-file.txt"), b"x").unwrap();

    let shot = workspace.path("navigation.bmp");
    let config = format!(
        "tray=0\nhide_on_blur=0\nshow_on_start=1\nrecent=0\nfile_roots={}\nscan_budget_ms=200\nresult_limit=40\n",
        tree.display()
    );

    // "display" matches several Windows settings (Display, Advanced display,
    // Graphics settings, Project display) synchronously via the local catalog,
    // giving us enough hits to exercise selection movement past index 0.
    //
    // `filter settings` restricts results to a single section so the top-ranked
    // hit (index 0 in the hits array) is also the first displayed row. Without
    // the filter, the Apps section displays before Settings even when the top
    // hit is a setting, and select_first_row() would land on index 1.
    //
    // Each `key` command posts WM_KEYDOWN asynchronously via PostMessageW; a
    // short `wait` after each one lets the UI thread process the posted key
    // before the next `assert` sends its synchronous WM_APP_DUMP. Without the
    // wait the assert can read pre-key state (a race the existing gui.rs
    // test also exhibits on this machine).
    let script = format!(
        r#"
wait 250
filter settings
type display
wait 150
waitfor file.status != scanning 3000
assert focus == edit
assert count >= 1
assert duplicates == 0
screenshot {shot}
key down
wait 40
assert focus == list
assert selected == 0
key down
wait 40
assert selected == 1
key up
wait 40
assert selected == 0
key end
wait 40
assert selected >= 1
key home
wait 40
assert selected == 0
key pagedown
wait 40
assert selected >= 1
key pageup
wait 40
assert selected == 0
key tab
wait 40
assert actions >= 1
key right
wait 40
assert actions >= 1
key esc
wait 40
assert actions == 0
key esc
wait 40
assert focus == edit
key esc
wait 40
assert query ==
key esc
wait 40
assert visible == false
quit
"#,
        shot = shot.display()
    );

    let result = run_app(&workspace, &config, &script, &[]);
    assert_passed(&result);

    let size = std::fs::metadata(&shot).map(|m| m.len()).unwrap_or(0);
    assert!(
        size > 10_000,
        "navigation screenshot missing or too small ({size} bytes)\n{}",
        result.log
    );
}
