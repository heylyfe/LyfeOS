use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "notes-cli-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_notes"));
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
fn quick_capture_and_inbox_handoff_create_unique_files_without_overwriting() {
    let dir = TestDir::new();
    for _ in 0..2 {
        let captured = dir.command().args(["note", "capture"]).output().unwrap();
        assert!(captured.status.success());
    }
    let documents = if cfg!(windows) { "Documents" } else { "lyfeos" };
    let vault = dir.0.join(documents).join("LyfeOS Notes");
    let sticky = vault.join("Sticky Notes");
    assert_eq!(std::fs::read_dir(&sticky).unwrap().count(), 2);

    let created = dir
        .command()
        .args(["note", "new", "Inbox owner"])
        .output()
        .unwrap();
    assert!(created.status.success());
    std::fs::create_dir_all(vault.join("Inbox")).unwrap();
    let existing = vault.join("Inbox/Inbox owner.md");
    std::fs::write(&existing, "keep me").unwrap();
    let sent = dir
        .command()
        .args(["note", "inbox", "Inbox owner.md"])
        .output()
        .unwrap();
    assert!(
        sent.status.success(),
        "{}",
        String::from_utf8_lossy(&sent.stderr)
    );
    assert!(String::from_utf8(sent.stdout)
        .unwrap()
        .contains("Inbox/Inbox owner-2.md"));
    assert_eq!(std::fs::read_to_string(existing).unwrap(), "keep me");
    assert_eq!(
        std::fs::read_to_string(vault.join("Inbox/Inbox owner-2.md")).unwrap(),
        "# Inbox owner\n"
    );
    assert!(sticky.join("Inbox owner.md").exists());
}

#[test]
fn notes_cli_round_trips_plain_markdown_and_trash() {
    let dir = TestDir::new();
    let created = dir
        .command()
        .args(["note", "new", "Owner test"])
        .output()
        .unwrap();
    assert!(created.status.success());
    let listed = dir.command().args(["note", "list"]).output().unwrap();
    assert!(String::from_utf8(listed.stdout)
        .unwrap()
        .contains("Owner test.md"));

    let mut child = dir
        .command()
        .args(["note", "save", "Owner test.md"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"# Updated\n\nPlain markdown\n")
        .unwrap();
    assert!(child.wait().unwrap().success());
    let opened = dir
        .command()
        .args(["note", "open", "Owner test.md"])
        .output()
        .unwrap();
    assert!(String::from_utf8(opened.stdout)
        .unwrap()
        .contains("Plain markdown"));

    let deleted = dir
        .command()
        .args(["note", "delete", "Owner test.md"])
        .output()
        .unwrap();
    assert!(deleted.status.success());
    assert!(String::from_utf8(deleted.stdout)
        .unwrap()
        .contains(".trash"));
}
