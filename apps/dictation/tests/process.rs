#![cfg(all(feature = "test-worker", unix))]
#![allow(unsafe_code)]

use dictation::session::{transcribe_recording, Recording, SAMPLE_RATE};
use dictation::transcript::TranscriptOutcome;
use lyfe_voice::audio::{AudioData, CancellationToken};
use lyfe_voice::core_contract::{Language, WorkerProcessConfig};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

fn config(pid_file: &Path, startup_delay_ms: u64) -> WorkerProcessConfig {
    WorkerProcessConfig::new(
        env!("CARGO_BIN_EXE_dictation-test-worker"),
        vec![
            "--pid-file".into(),
            pid_file.to_string_lossy().into_owned(),
            "--startup-delay-ms".into(),
            startup_delay_ms.to_string(),
        ],
        Duration::from_secs(10),
    )
    .unwrap()
}

fn recording() -> Recording {
    let mut recording = Recording::default();
    recording
        .push(AudioData::mono(
            vec![0.25; SAMPLE_RATE as usize],
            SAMPLE_RATE,
        ))
        .unwrap();
    recording
}

fn read_pid(path: &Path) -> u32 {
    std::fs::read_to_string(path)
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

fn process_exists(pid: u32) -> bool {
    unsafe extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }
    let result = unsafe { kill(pid as i32, 0) };
    result == 0 || std::io::Error::last_os_error().raw_os_error() == Some(1)
}

fn assert_process_exited(pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while process_exists(pid) {
        assert!(Instant::now() < deadline, "worker {pid} is still running");
        thread::sleep(Duration::from_millis(20));
    }
}

fn wait_for_pid(path: &Path) -> u32 {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Ok(value) = std::fs::read_to_string(path) {
            if let Ok(pid) = value.trim().parse() {
                return pid;
            }
        }
        assert!(Instant::now() < deadline, "worker did not write its PID");
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn worker_exits_before_transcription_returns_without_media_files() {
    let directory = tempfile::tempdir().unwrap();
    let pid_file = directory.path().join("worker.pid");
    let outcome = transcribe_recording(
        &recording(),
        Language::English,
        config(&pid_file, 0),
        &CancellationToken::new(),
    )
    .unwrap();
    assert_eq!(outcome, TranscriptOutcome::Text("hello from worker".into()));
    assert_process_exited(read_pid(&pid_file));
    let files: Vec<PathBuf> = std::fs::read_dir(directory.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(files, vec![pid_file]);
}

#[test]
fn escape_cancels_startup_and_kills_the_worker() {
    let directory = tempfile::tempdir().unwrap();
    let pid_file = directory.path().join("worker.pid");
    let cancel = CancellationToken::new();
    let thread_cancel = cancel.clone();
    let worker = config(&pid_file, 5_000);
    let pending = thread::spawn(move || {
        transcribe_recording(&recording(), Language::English, worker, &thread_cancel)
    });
    let pid = wait_for_pid(&pid_file);
    cancel.cancel();
    let outcome = pending.join().unwrap().unwrap();
    assert_eq!(outcome, TranscriptOutcome::Cancelled);
    assert_process_exited(pid);
}
