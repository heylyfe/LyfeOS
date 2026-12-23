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
        // JARVIS asks this way, after its own yes or no question.
        (Some("--play"), Some(name), None) => run(Some(Asked::Play(name))),
        (Some("--record"), Some(name), None) => run(Some(Asked::Record(name))),
        _ => Err("Usage: automation [--play NAME | --record NAME]".into()),
    };
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("automation: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// What JARVIS or a shortcut wants.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone)]
enum Asked {
    Play(String),
    /// "Watch me do this": without a name, the window asks for one after it.
    Record(String),
}

#[cfg(windows)]
fn run(asked: Option<Asked>) -> Result<(), String> {
    windows::run(asked)
}

#[cfg(not(windows))]
fn run(_asked: Option<Asked>) -> Result<(), String> {
    Err("Automation needs Windows".into())
}
