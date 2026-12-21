#[cfg(windows)]
mod windows;

use daily_core::app::{parse_command, Command, Config};
use daily_core::notes::Notes;
use std::io::Read;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let result = if args.is_empty() {
        launch()
    } else if args.len() == 1 && matches!(args[0].as_str(), "--help" | "-h" | "help") {
        print_help();
        Ok(())
    } else {
        run_command(&args.join(" "))
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("notes: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run_command(line: &str) -> Result<(), String> {
    let command = parse_command(line).map_err(|error| error.to_string())?;
    let notes = Notes::new(Config::for_user().notes_root);
    let mut markdown = String::new();
    if matches!(&command, Command::NoteSave { .. }) {
        std::io::stdin()
            .read_to_string(&mut markdown)
            .map_err(|error| format!("failed to read Markdown: {error}"))?;
        if markdown.is_empty() {
            return Err("refusing to save a note from empty CLI input".into());
        }
    }
    match command {
        Command::NotesList => {
            for note in notes.list().map_err(|error| error.to_string())? {
                println!("{} — {}", note.path, note.title);
            }
        }
        Command::NoteNew { title } => {
            let note = notes
                .create(&title, &markdown)
                .map_err(|error| error.to_string())?;
            println!("created {}", note.path);
        }
        Command::NoteCapture => {
            let unix_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|error| format!("system clock is before the Unix epoch: {error}"))?
                .as_millis();
            let unix_ms = u64::try_from(unix_ms)
                .map_err(|_| "system clock timestamp is outside the supported range".to_owned())?;
            let note = notes
                .quick_capture(unix_ms)
                .map_err(|error| error.to_string())?;
            println!("created {}", note.path);
        }
        Command::NoteInbox { path } => {
            let inbox = notes
                .send_to_inbox(&path)
                .map_err(|error| error.to_string())?;
            println!("created {inbox}; original {path} kept");
        }
        Command::NoteOpen { path } => {
            let note = notes.open(&path).map_err(|error| error.to_string())?;
            print!("{}", note.markdown);
        }
        Command::NoteSave { path } => {
            let note = notes
                .save(&path, &markdown)
                .map_err(|error| error.to_string())?;
            println!("saved {}", note.path);
        }
        Command::NoteDelete { path } => {
            let trash = notes.delete(&path).map_err(|error| error.to_string())?;
            println!("moved {path} to {}", trash.display());
        }
        _ => return Err("this command belongs to another Daily app; type --help".into()),
    }
    Ok(())
}

fn print_help() {
    println!("note list | note new <title> | note capture | note open <file.md>");
    println!("note save <file.md> < Markdown-from-stdin | note delete|inbox <file.md>");
    println!(
        "Notes are plain UTF-8 Markdown in the existing LyfeOS Notes vault; no cloud or telemetry."
    );
}

#[cfg(windows)]
fn launch() -> Result<(), String> {
    windows::run()
}

#[cfg(not(windows))]
fn launch() -> Result<(), String> {
    print_help();
    println!("The sticky-note windows are Windows-only; file commands work on this platform.");
    Ok(())
}
