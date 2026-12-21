use clipboard_history::{History, HistoryConfig, Storage};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn run(history: &Path, pins: &Path, arguments: &[&str], input: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_clipboard"));
    command
        .arg("--file")
        .arg(history)
        .arg("--pins-file")
        .arg(pins)
        .args(arguments)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if input.is_some() {
        command.stdin(Stdio::piped());
    }
    let mut child = command.spawn().unwrap();
    if let Some(input) = input {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
    }
    child.wait_with_output().unwrap()
}

#[test]
fn cli_captures_lists_reveals_and_clears_only_history() {
    let directory = tempfile::tempdir().unwrap();
    let history = directory.path().join("history.json");
    let pins = directory.path().join("pins.json");
    let output = run(
        &history,
        &pins,
        &["capture", "--stdin", "--app", "editor"],
        Some("hello from stdin"),
    );
    assert!(output.status.success(), "{output:?}");

    let output = run(&history, &pins, &["list"], None);
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("text"));
    assert!(stdout.contains("editor"));
    assert!(!stdout.contains("hello from stdin"));

    let output = run(&history, &pins, &["show", "1"], None);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "hello from stdin\n"
    );

    let output = run(
        &history,
        &pins,
        &["pin", "1", "--label", "Greeting", "--category", "Emails"],
        None,
    );
    assert!(output.status.success(), "{output:?}");
    let output = run(&history, &pins, &["clear"], None);
    assert!(output.status.success(), "{output:?}");
    assert!(!history.exists());
    let output = run(&history, &pins, &["pins", "--query", "greeting"], None);
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("Greeting"));
}

#[test]
fn cli_does_not_persist_excluded_sensitive_input() {
    let directory = tempfile::tempdir().unwrap();
    let history = directory.path().join("history.json");
    let pins = directory.path().join("pins.json");
    let output = run(
        &history,
        &pins,
        &["capture", "--stdin"],
        Some("password=hunter2"),
    );
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("excluded:"));
    assert!(!history.exists());
    assert!(!pins.exists());
}

#[test]
fn cli_pin_editing_search_and_sensitive_warning_work() {
    let directory = tempfile::tempdir().unwrap();
    let history_path = directory.path().join("history.json");
    let pins_path = directory.path().join("pins.json");
    let mut history = History::new(HistoryConfig {
        sensitive_filter: false,
        max_age_seconds: None,
        ..HistoryConfig::default()
    })
    .unwrap();
    history
        .capture("api_key=abc123".to_string(), None, 1_000)
        .unwrap();
    Storage::new(&history_path).save(&history, None).unwrap();

    let output = run(
        &history_path,
        &pins_path,
        &["pin", "1", "--label", "Warning"],
        None,
    );
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("warning"));
    let output = run(
        &history_path,
        &pins_path,
        &["pin", "1", "--label", "Warning", "--allow-sensitive"],
        None,
    );
    assert!(output.status.success(), "{output:?}");
    let output = run(
        &history_path,
        &pins_path,
        &[
            "edit-pin",
            "1",
            "--label",
            "Edited",
            "--category",
            "Code snippets",
            "--text",
            "fn main() {}",
            "--allow-sensitive",
        ],
        None,
    );
    assert!(output.status.success(), "{output:?}");
    let output = run(
        &history_path,
        &pins_path,
        &["pins", "--query", "code edited"],
        None,
    );
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("Edited"));
}

#[test]
fn cli_pin_export_and_import_are_local_and_non_destructive() {
    let directory = tempfile::tempdir().unwrap();
    let history = directory.path().join("history.json");
    let pins = directory.path().join("pins.json");
    let export = directory.path().join("export.json");
    let output = run(
        &history,
        &pins,
        &["capture", "--stdin"],
        Some("user@example.test"),
    );
    assert!(output.status.success(), "{output:?}");
    let output = run(
        &history,
        &pins,
        &["pin", "1", "--label", "Email", "--category", "Emails"],
        None,
    );
    assert!(output.status.success(), "{output:?}");
    let output = run(
        &history,
        &pins,
        &["pins-export", export.to_str().unwrap()],
        None,
    );
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("plaintext"));

    let other_history = directory.path().join("other-history.json");
    let other_pins = directory.path().join("other-pins.json");
    let output = run(
        &other_history,
        &other_pins,
        &["pins-import", export.to_str().unwrap()],
        None,
    );
    assert!(output.status.success(), "{output:?}");
    let output = run(&other_history, &other_pins, &["pins"], None);
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("Email"));
}

#[test]
fn cli_prunes_expired_entries_before_revealing_them() {
    let directory = tempfile::tempdir().unwrap();
    let history_path = directory.path().join("history.json");
    let pins_path = directory.path().join("pins.json");
    let mut history = History::new(HistoryConfig {
        max_age_seconds: Some(1),
        ..HistoryConfig::default()
    })
    .unwrap();
    history
        .capture("expired text".to_string(), None, 0)
        .unwrap();
    let storage = Storage::new(&history_path);
    storage.save(&history, None).unwrap();

    let output = run(&history_path, &pins_path, &["show", "1"], None);
    assert!(!output.status.success());
    assert_eq!(storage.load(None).unwrap().history.len(), 0);
    assert!(!fs::read_to_string(&history_path)
        .unwrap()
        .contains("expired text"));
}

#[test]
fn cli_clear_all_removes_history_and_preserves_pins() {
    let directory = tempfile::tempdir().unwrap();
    let history = directory.path().join("history.json");
    let pins = directory.path().join("pins.json");
    let output = run(
        &history,
        &pins,
        &["capture", "--stdin", "--app", "editor"],
        Some("clear this history"),
    );
    assert!(output.status.success(), "{output:?}");
    let output = run(
        &history,
        &pins,
        &["pin", "1", "--label", "Keep me", "--category", "Emails"],
        None,
    );
    assert!(output.status.success(), "{output:?}");

    let output = run(&history, &pins, &["clear-all"], None);
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("pins were preserved"));
    assert!(!history.exists());

    let output = run(&history, &pins, &["list"], None);
    assert!(output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty());
    let output = run(&history, &pins, &["pins", "--query", "keep"], None);
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("Keep me"));
}

#[test]
fn cli_excludes_password_manager_sources_and_formats_by_default() {
    let directory = tempfile::tempdir().unwrap();
    let history = directory.path().join("history.json");
    let pins = directory.path().join("pins.json");
    for (app, input) in [
        ("KeePassXC.exe", "ordinary-looking text"),
        (
            "editor",
            "Title,Username,Password,URL\nexample,user,fake-value,https://example.test",
        ),
    ] {
        let output = run(
            &history,
            &pins,
            &["capture", "--stdin", "--app", app],
            Some(input),
        );
        assert!(output.status.success(), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("excluded:"));
        assert!(!history.exists());
        assert!(!pins.exists());
    }
}
