use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "clock-cli-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_clock"));
        command
            .env("XDG_DATA_HOME", &self.0)
            .env("APPDATA", &self.0)
            .env("USERPROFILE", &self.0);
        command
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn clock_cli_persists_timers_and_world_clocks_in_isolated_data() {
    let dir = TestDir::new();
    let timer = dir
        .command()
        .args(["timer", "start", "1h", "owner-test"])
        .output()
        .unwrap();
    assert!(timer.status.success());
    let status = dir.command().arg("status").output().unwrap();
    assert!(status.status.success());
    assert!(String::from_utf8(status.stdout)
        .unwrap()
        .contains("owner-test"));

    let added = dir
        .command()
        .args(["world", "add", "Europe/London"])
        .output()
        .unwrap();
    assert!(added.status.success());
    let world = dir.command().args(["world", "list"]).output().unwrap();
    assert!(world.status.success());
    assert!(String::from_utf8(world.stdout)
        .unwrap()
        .contains("Europe/London"));

    let focus = dir.command().args(["timer", "pomodoro"]).output().unwrap();
    assert!(focus.status.success());
    let repeating = dir
        .command()
        .args([
            "alarm",
            "repeat",
            "07:30",
            "Mon,Wed,Fri",
            "UTC",
            "Owner",
            "repeat",
        ])
        .output()
        .unwrap();
    assert!(repeating.status.success());
    let status = dir.command().arg("status").output().unwrap();
    let status = String::from_utf8(status.stdout).unwrap();
    assert!(status.contains("Pomodoro focus"));
    assert!(status.contains("repeating"));

    let wrong_app = dir.command().args(["calc", "1+1"]).output().unwrap();
    assert!(!wrong_app.status.success());
}
