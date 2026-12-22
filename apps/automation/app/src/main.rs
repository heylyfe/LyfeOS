#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod draw;
#[cfg(windows)]
mod input;
#[cfg(windows)]
mod pill;
#[cfg(windows)]
mod windows;

fn main() -> std::process::ExitCode {
    let mut args = std::env::args().skip(1);
    let result = match (args.next().as_deref(), args.next(), args.next()) {
        (None, ..) => run(None),
        // JARVIS starts a macro this way, after its own yes or no question.
        (Some("--play"), Some(name), None) => run(Some(name)),
        _ => Err("Usage: automation [--play NAME]".into()),
    };
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("automation: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn run(play: Option<String>) -> Result<(), String> {
    windows::run(play)
}

#[cfg(not(windows))]
fn run(_play: Option<String>) -> Result<(), String> {
    Err("Automation needs Windows".into())
}
