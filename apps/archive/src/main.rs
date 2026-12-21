use archive::{
    extract_archive_with_control, ArchiveError, ExtractionControl, ExtractionOptions,
    ExtractionPhase, ExtractionProgress, OverwriteBehavior, OverwriteDecision,
};
use std::collections::VecDeque;
use std::env;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

const USAGE: &str = "usage: archive extract <archive> <destination>\n\
During extraction, type cancel and press Enter to stop.\n\
For an existing file, type yes to replace, no to keep it, or cancel to stop.";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = env::args_os().skip(1);
    let command = arguments.next().ok_or_else(|| invalid_input(USAGE))?;
    if command != "extract" {
        return Err(invalid_input(USAGE).into());
    }
    let archive = PathBuf::from(arguments.next().ok_or_else(|| invalid_input(USAGE))?);
    let destination = PathBuf::from(arguments.next().ok_or_else(|| invalid_input(USAGE))?);
    if arguments.next().is_some() {
        return Err(invalid_input(USAGE).into());
    }

    let options = ExtractionOptions {
        overwrite: OverwriteBehavior::Replace,
        ..Default::default()
    };
    let receiver = spawn_input();
    let mut control = ConsoleControl::new(receiver);
    let result = extract_archive_with_control(&archive, &destination, &options, &mut control);
    control.finish_live();
    let report = result?;
    println!(
        "Extracted {} files; skipped {} entries; processed {} bytes.",
        report.entries.len(),
        report.skipped.len(),
        report.total_bytes_written
    );
    Ok(())
}

fn spawn_input() -> Receiver<String> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let stdin = io::stdin();
        for line in stdin.lock().lines() {
            match line {
                Ok(line) => {
                    if sender.send(line).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    receiver
}

struct ConsoleControl {
    receiver: Receiver<String>,
    pending: VecDeque<String>,
    last_phase: Option<ExtractionPhase>,
}

impl ConsoleControl {
    fn new(receiver: Receiver<String>) -> Self {
        Self {
            receiver,
            pending: VecDeque::new(),
            last_phase: None,
        }
    }

    fn poll_input(&mut self) -> Result<(), ArchiveError> {
        loop {
            match self.receiver.try_recv() {
                Ok(line) => {
                    if is_cancel(&line) {
                        return Err(ArchiveError::Cancelled);
                    }
                    self.pending.push_back(line);
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => return Ok(()),
            }
        }
    }

    fn finish_live(&mut self) {
        if is_live(self.last_phase) {
            eprintln!();
        }
        self.last_phase = None;
        let _ = io::stderr().flush();
    }
}

impl ExtractionControl for ConsoleControl {
    fn progress(&mut self, progress: ExtractionProgress<'_>) -> Result<(), ArchiveError> {
        self.poll_input()?;
        let phase = progress.phase;
        if is_live(Some(phase)) {
            if is_live(self.last_phase) && self.last_phase != Some(phase) {
                eprintln!();
            }
            eprint!("\r{}", render_progress(&progress));
        } else {
            if is_live(self.last_phase) {
                eprintln!();
            }
            eprintln!("{}", render_progress(&progress));
        }
        self.last_phase = Some(phase);
        io::stderr().flush()?;
        Ok(())
    }

    fn confirm_overwrite(&mut self, path: &Path) -> Result<OverwriteDecision, ArchiveError> {
        self.poll_input()?;
        self.finish_live();
        eprintln!("Output file '{}' already exists.", path.display());
        loop {
            eprint!("Replace it? Type yes to replace, no to keep it, or cancel: ");
            io::stderr().flush()?;
            let line = match self.pending.pop_front() {
                Some(line) => line,
                None => self.receiver.recv().map_err(|_| {
                    ArchiveError::Io(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "overwrite confirmation input closed",
                    ))
                })?,
            };
            if is_cancel(&line) {
                return Err(ArchiveError::Cancelled);
            }
            match line.trim().to_ascii_lowercase().as_str() {
                "y" | "yes" => return Ok(OverwriteDecision::Replace),
                "n" | "no" => return Ok(OverwriteDecision::Skip),
                _ => eprintln!("Please type yes, no, or cancel."),
            }
        }
    }
}

fn is_live(phase: Option<ExtractionPhase>) -> bool {
    matches!(
        phase,
        Some(ExtractionPhase::Hashing) | Some(ExtractionPhase::Extracting)
    )
}

fn is_cancel(line: &str) -> bool {
    line.trim().eq_ignore_ascii_case("cancel")
}

fn render_progress(progress: &ExtractionProgress<'_>) -> String {
    match progress.phase {
        ExtractionPhase::Hashing => format!(
            "Hashing archive: {}/{} bytes ({})",
            progress.current_entry_bytes,
            progress.current_entry_size,
            format_percent(progress.current_percent())
        ),
        ExtractionPhase::Planning
            if progress.total_entries == 0 && progress.total_bytes_expected == 0 =>
        {
            "Planning archive: validating entries...".to_string()
        }
        ExtractionPhase::Planning => format!(
            "Plan ready: {} entries, {} bytes",
            progress.total_entries, progress.total_bytes_expected
        ),
        ExtractionPhase::Extracting => format!(
            "Extracting {}/{}: {} | entry {}/{} bytes ({}) | total {}/{} bytes ({})",
            progress.entry_index + 1,
            progress.total_entries,
            progress.current_entry.unwrap_or("unknown"),
            progress.current_entry_bytes,
            progress.current_entry_size,
            format_percent(progress.current_percent()),
            progress.total_bytes_processed,
            progress.total_bytes_expected,
            format_percent(progress.total_percent())
        ),
        ExtractionPhase::Completed => format!(
            "Completed: {}/{} entries, {} bytes ({})",
            progress.completed_entries,
            progress.total_entries,
            progress.total_bytes_processed,
            format_percent(progress.total_percent())
        ),
    }
}

fn format_percent(percent: Option<f64>) -> String {
    percent
        .map(|value| format!("{value:.0}%"))
        .unwrap_or_else(|| "n/a".to_string())
}

fn invalid_input(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}
