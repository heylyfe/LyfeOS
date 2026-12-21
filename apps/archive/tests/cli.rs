mod common;

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use common::*;

fn run(archive: &Path, destination: &Path, input: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_archive"));
    command
        .arg("extract")
        .arg(archive)
        .arg(destination)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if input.is_some() {
        command.stdin(Stdio::piped());
    } else {
        command.stdin(Stdio::null());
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
fn cli_shows_hashing_planning_entry_progress_and_completion() {
    let f = fixture("cli-progress.zip");
    write_zip(
        &f.archive,
        &[
            ZipSpec::stored("large.bin", &vec![0x42; 128 * 1024]),
            ZipSpec::stored("small.txt", b"small"),
        ],
    );
    let output = run(&f.archive, &f.dest, None);
    assert!(output.status.success(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Hashing archive:"), "{stderr}");
    assert!(stderr.contains("Plan ready: 2 entries"), "{stderr}");
    assert!(stderr.contains("Extracting 1/2: large.bin"), "{stderr}");
    assert!(stderr.contains("Completed: 2/2 entries"), "{stderr}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("Extracted 2 files"));
    assert_eq!(read(&f.dest.join("small.txt")), b"small");
}

#[test]
fn cli_overwrite_no_preserves_existing_file() {
    let f = fixture("cli-no.zip");
    write_zip(&f.archive, &[ZipSpec::file("a.txt", b"new")]);
    std::fs::write(f.dest.join("a.txt"), b"original").unwrap();
    let output = run(&f.archive, &f.dest, Some("no\n"));
    assert!(output.status.success(), "{output:?}");
    assert_eq!(read(&f.dest.join("a.txt")), b"original");
    assert!(String::from_utf8_lossy(&output.stderr).contains("already exists"));
    assert!(String::from_utf8_lossy(&output.stdout).contains("skipped 1 entries"));
}

#[test]
fn cli_overwrite_yes_replaces_after_explicit_answer() {
    let f = fixture("cli-yes.zip");
    write_zip(&f.archive, &[ZipSpec::file("a.txt", b"new")]);
    std::fs::write(f.dest.join("a.txt"), b"original").unwrap();
    let output = run(&f.archive, &f.dest, Some("yes\n"));
    assert!(output.status.success(), "{output:?}");
    assert_eq!(read(&f.dest.join("a.txt")), b"new");
    assert!(String::from_utf8_lossy(&output.stderr).contains("already exists"));
}

#[test]
fn cli_cancel_preserves_existing_file() {
    let f = fixture("cli-cancel.zip");
    write_zip(&f.archive, &[ZipSpec::file("a.txt", b"new")]);
    std::fs::write(f.dest.join("a.txt"), b"original").unwrap();
    let output = run(&f.archive, &f.dest, Some("cancel\n"));
    assert!(!output.status.success(), "{output:?}");
    assert_eq!(read(&f.dest.join("a.txt")), b"original");
    assert!(String::from_utf8_lossy(&output.stderr).contains("cancelled"));
}

#[test]
fn cli_closed_overwrite_input_fails_without_replacing() {
    let f = fixture("cli-closed.zip");
    write_zip(&f.archive, &[ZipSpec::file("a.txt", b"new")]);
    std::fs::write(f.dest.join("a.txt"), b"original").unwrap();
    let output = run(&f.archive, &f.dest, None);
    assert!(!output.status.success(), "{output:?}");
    assert_eq!(read(&f.dest.join("a.txt")), b"original");
    assert!(String::from_utf8_lossy(&output.stderr).contains("confirmation input closed"));
}
