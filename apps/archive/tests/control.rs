mod common;

use std::path::PathBuf;

use archive::{
    extract_archive_with_control, ArchiveError, ExtractionControl, ExtractionOptions,
    ExtractionPhase, ExtractionProgress, OverwriteBehavior, OverwriteDecision, SkipReason,
};
use common::*;

#[derive(Debug)]
struct Event {
    phase: ExtractionPhase,
    entry_index: usize,
    completed_entries: usize,
    total_entries: usize,
    current_entry: Option<String>,
    current_entry_bytes: u64,
    current_entry_size: u64,
    total_bytes_processed: u64,
    total_bytes_expected: u64,
    current_percent: Option<f64>,
    total_percent: Option<f64>,
}

impl Event {
    fn new(progress: ExtractionProgress<'_>) -> Self {
        Self {
            phase: progress.phase,
            entry_index: progress.entry_index,
            completed_entries: progress.completed_entries,
            total_entries: progress.total_entries,
            current_entry: progress.current_entry.map(str::to_string),
            current_entry_bytes: progress.current_entry_bytes,
            current_entry_size: progress.current_entry_size,
            total_bytes_processed: progress.total_bytes_processed,
            total_bytes_expected: progress.total_bytes_expected,
            current_percent: progress.current_percent(),
            total_percent: progress.total_percent(),
        }
    }
}

#[derive(Default)]
struct RecordingControl {
    events: Vec<Event>,
    confirmations: Vec<PathBuf>,
    decision: Option<OverwriteDecision>,
    cancel_hashing: bool,
    cancel_extracting_after: Option<u64>,
}

impl ExtractionControl for RecordingControl {
    fn progress(&mut self, progress: ExtractionProgress<'_>) -> Result<(), ArchiveError> {
        let cancel_hashing = self.cancel_hashing
            && progress.phase == ExtractionPhase::Hashing
            && progress.current_entry_bytes > 0;
        let cancel_extracting = self.cancel_extracting_after.is_some_and(|limit| {
            progress.phase == ExtractionPhase::Extracting && progress.current_entry_bytes >= limit
        });
        self.events.push(Event::new(progress));
        if cancel_hashing || cancel_extracting {
            Err(ArchiveError::Cancelled)
        } else {
            Ok(())
        }
    }

    fn confirm_overwrite(
        &mut self,
        path: &std::path::Path,
    ) -> Result<OverwriteDecision, ArchiveError> {
        self.confirmations.push(path.to_path_buf());
        Ok(self.decision.unwrap_or(OverwriteDecision::Skip))
    }
}

#[test]
fn progress_covers_hashing_planning_streaming_and_completion() {
    let f = fixture("progress.zip");
    let large = vec![0x5a; 256 * 1024];
    write_zip(
        &f.archive,
        &[
            ZipSpec::stored("large.bin", &large),
            ZipSpec::stored("small.txt", b"done"),
        ],
    );
    let mut control = RecordingControl::default();
    let report = extract_archive_with_control(
        &f.archive,
        &f.dest,
        &ExtractionOptions::default(),
        &mut control,
    )
    .unwrap();

    assert_eq!(report.entries.len(), 2);
    assert_eq!(
        control.events.first().unwrap().phase,
        ExtractionPhase::Hashing
    );
    assert!(control.events.iter().any(|event| {
        event.phase == ExtractionPhase::Planning
            && event.total_entries == 2
            && event.total_bytes_expected == (large.len() + 4) as u64
    }));
    assert!(control.events.iter().any(|event| {
        event.phase == ExtractionPhase::Extracting
            && event.current_entry.as_deref() == Some("large.bin")
            && event.current_entry_bytes >= 64 * 1024
            && event.current_entry_size == large.len() as u64
            && event.current_percent.is_some_and(|percent| percent > 0.0)
    }));
    let completed = control.events.last().unwrap();
    assert_eq!(completed.phase, ExtractionPhase::Completed);
    assert_eq!(completed.completed_entries, 2);
    assert_eq!(completed.total_entries, 2);
    assert_eq!(completed.entry_index, 2);
    assert_eq!(completed.total_bytes_processed, (large.len() + 4) as u64);
    assert_eq!(completed.total_percent, Some(100.0));
}

#[test]
fn cancellation_during_hashing_writes_nothing() {
    let f = fixture("cancel-hash.zip");
    write_zip(
        &f.archive,
        &[ZipSpec::stored("large.bin", &vec![0u8; 1024 * 1024])],
    );
    let mut control = RecordingControl {
        cancel_hashing: true,
        ..Default::default()
    };
    let err = extract_archive_with_control(
        &f.archive,
        &f.dest,
        &ExtractionOptions::default(),
        &mut control,
    )
    .unwrap_err();
    assert!(matches!(err, ArchiveError::Cancelled));
    assert_eq!(std::fs::read_dir(&f.dest).unwrap().count(), 0);
}

#[test]
fn cancellation_during_streaming_removes_only_the_partial_file() {
    let f = fixture("cancel-stream.zip");
    write_zip(
        &f.archive,
        &[
            ZipSpec::stored("complete.txt", b"complete"),
            ZipSpec::stored("large.bin", &vec![0x33; 4 * 1024 * 1024]),
        ],
    );
    let mut control = RecordingControl {
        cancel_extracting_after: Some(128 * 1024),
        ..Default::default()
    };
    let err = extract_archive_with_control(
        &f.archive,
        &f.dest,
        &ExtractionOptions::default(),
        &mut control,
    )
    .unwrap_err();
    assert!(matches!(err, ArchiveError::Cancelled));
    assert_eq!(read(&f.dest.join("complete.txt")), b"complete");
    assert!(!f.dest.join("large.bin").exists());
    assert_eq!(std::fs::read_dir(&f.dest).unwrap().count(), 1);
}

#[test]
fn declined_overwrite_preserves_existing_and_reports_skip() {
    let f = fixture("decline.zip");
    write_zip(&f.archive, &[ZipSpec::file("a.txt", b"new")]);
    std::fs::write(f.dest.join("a.txt"), b"original").unwrap();
    let options = ExtractionOptions {
        overwrite: OverwriteBehavior::Replace,
        ..Default::default()
    };
    let mut control = RecordingControl {
        decision: Some(OverwriteDecision::Skip),
        ..Default::default()
    };
    let report = extract_archive_with_control(&f.archive, &f.dest, &options, &mut control).unwrap();
    assert_eq!(read(&f.dest.join("a.txt")), b"original");
    assert_eq!(control.confirmations.len(), 1);
    assert!(control.confirmations[0].ends_with("a.txt"));
    assert!(report
        .skipped
        .iter()
        .any(|entry| entry.name == "a.txt" && entry.reason == SkipReason::AlreadyExists));
}

#[test]
fn approved_overwrite_replaces_after_confirmation() {
    let f = fixture("approve.zip");
    write_zip(&f.archive, &[ZipSpec::file("a.txt", b"new")]);
    std::fs::write(f.dest.join("a.txt"), b"original").unwrap();
    let options = ExtractionOptions {
        overwrite: OverwriteBehavior::Replace,
        ..Default::default()
    };
    let mut control = RecordingControl {
        decision: Some(OverwriteDecision::Replace),
        ..Default::default()
    };
    extract_archive_with_control(&f.archive, &f.dest, &options, &mut control).unwrap();
    assert_eq!(read(&f.dest.join("a.txt")), b"new");
    assert_eq!(control.confirmations.len(), 1);
}

#[test]
fn cancellation_during_approved_replace_preserves_original_and_removes_temporary() {
    let f = fixture("cancel-replace.zip");
    write_zip(
        &f.archive,
        &[ZipSpec::stored("a.txt", &vec![0x44; 4 * 1024 * 1024])],
    );
    std::fs::write(f.dest.join("a.txt"), b"original").unwrap();
    let options = ExtractionOptions {
        overwrite: OverwriteBehavior::Replace,
        ..Default::default()
    };
    let mut control = RecordingControl {
        decision: Some(OverwriteDecision::Replace),
        cancel_extracting_after: Some(128 * 1024),
        ..Default::default()
    };
    let err =
        extract_archive_with_control(&f.archive, &f.dest, &options, &mut control).unwrap_err();
    assert!(matches!(err, ArchiveError::Cancelled));
    assert_eq!(read(&f.dest.join("a.txt")), b"original");
    assert_eq!(control.confirmations.len(), 1);
    assert_eq!(std::fs::read_dir(&f.dest).unwrap().count(), 1);
}
