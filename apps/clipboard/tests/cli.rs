use clipboard_history::{History, HistoryConfig, Storage};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn run(path: &Path, arguments: &[&str], input: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_clipboard"));
    command
        .arg("--file")
        .arg(path)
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
fn cli_captures_lists_reveals_and_clears_history() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("history.json");
    let output = run(
        &path,
        &["capture", "--stdin", "--app", "editor"],
        Some("hello from stdin"),
    );
    assert!(output.status.success(), "{:?}", output);
    assert!(String::from_utf8_lossy(&output.stdout).contains("captured entry 1"));

    let output = run(&path, &["list"], None);
    assert!(output.status.success(), "{:?}", output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("editor"));
    assert!(!stdout.contains("hello from stdin"));

    let output = run(&path, &["show", "1"], None);
    assert!(output.status.success(), "{:?}", output);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "hello from stdin\n"
    );

    let output = run(&path, &["clear"], None);
    assert!(output.status.success(), "{:?}", output);
    assert!(!path.exists());
}

#[test]
fn cli_does_not_persist_excluded_sensitive_input() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("history.json");
    let output = run(&path, &["capture", "--stdin"], Some("password=hunter2"));
    assert!(output.status.success(), "{:?}", output);
    assert!(String::from_utf8_lossy(&output.stdout).contains("excluded:"));
    assert!(!path.exists());
}

#[test]
fn cli_prunes_expired_entries_before_revealing_them() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("history.json");
    let mut history = History::new(HistoryConfig {
        max_age_seconds: Some(1),
        ..HistoryConfig::default()
    })
    .unwrap();
    history
        .capture("expired text".to_string(), None, 0)
        .unwrap();
    let storage = Storage::new(&path);
    storage.save(&history, None).unwrap();

    let output = run(&path, &["show", "1"], None);
    assert!(!output.status.success());
    assert_eq!(storage.load(None).unwrap().history.len(), 0);
    assert!(!fs::read_to_string(&path).unwrap().contains("expired text"));
}

#[test]
fn cli_manages_per_application_exclusions() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("history.json");
    let output = run(&path, &["exclude-app", "PrivateNotes"], None);
    assert!(output.status.success(), "{:?}", output);
    let output = run(
        &path,
        &["capture", "--stdin", "--app", "privatenotes.exe"],
        Some("note"),
    );
    assert!(output.status.success(), "{:?}", output);
    assert!(String::from_utf8_lossy(&output.stdout).contains("source application is excluded"));
    assert!(!fs::read_to_string(&path)
        .unwrap()
        .contains("\"entries\":[{"));

    let output = run(&path, &["allow-app", "privatenotes"], None);
    assert!(output.status.success(), "{:?}", output);
    let output = run(
        &path,
        &["capture", "--stdin", "--app", "privatenotes"],
        Some("note"),
    );
    assert!(output.status.success(), "{:?}", output);
    assert!(String::from_utf8_lossy(&output.stdout).contains("captured entry 1"));
}
