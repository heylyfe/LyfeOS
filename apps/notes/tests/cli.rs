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
