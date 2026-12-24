#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod moving;
#[cfg(windows)]
mod windows;

use std::process::ExitCode;

fn main() -> ExitCode {
    #[cfg(windows)]
    let result = match std::env::args().nth(1).as_deref() {
        Some("move") => moving::run(false),
        Some("offer") => moving::run(true),
        _ => windows::run(),
    };
    #[cfg(not(windows))]
    let result = Err::<(), _>("the Recovery window needs Windows");
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("recovery: {error}");
            ExitCode::FAILURE
        }
    }
}
