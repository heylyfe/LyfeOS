use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "calendar-cli-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_calendar"));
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
fn calendar_cli_keeps_events_in_plain_ics_files() {
    let dir = TestDir::new();
    let created = dir
        .command()
        .args([
            "event",
            "add",
            "2026-01-15T10:00",
            "2026-01-15T11:00",
            "UTC",
            "Owner event",
        ])
        .output()
        .unwrap();
    assert!(created.status.success());
    let created = String::from_utf8(created.stdout).unwrap();
    let uid = created
        .trim()
        .strip_prefix("created event ")
        .expect("new event uid");
    let event_path = if cfg!(windows) {
        dir.0.join("LyfeOS/Daily/calendar/events")
    } else {
        dir.0.join("lyfeos/daily/calendar/events")
    }
    .join(format!("{uid}.ics"));
    let ics = std::fs::read_to_string(event_path).unwrap();
    assert!(ics.contains("Owner event"));
    assert!(ics.contains(uid));

    let week = dir
        .command()
        .args(["calendar", "week", "2026-01-12"])
        .output()
        .unwrap();
    assert!(week.status.success());
    assert!(String::from_utf8(week.stdout)
        .unwrap()
        .contains("Owner event"));

    let export = dir.0.join("export.ics");
    let exported = dir
        .command()
        .arg("calendar")
        .arg("export")
        .arg(&export)
        .output()
        .unwrap();
    assert!(exported.status.success());
    assert!(std::fs::read_to_string(export)
        .unwrap()
        .contains("Owner event"));

    let wrong_app = dir
        .command()
        .args(["timer", "start", "1m", "wrong-app"])
        .output()
        .unwrap();
    assert!(!wrong_app.status.success());
}
