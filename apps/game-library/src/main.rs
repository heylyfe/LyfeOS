#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod window;

use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("game-library: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn run() -> Result<(), String> {
    Err("Game Library needs Windows".into())
}

#[cfg(windows)]
fn run() -> Result<(), String> {
    if std::env::args().nth(1).as_deref() == Some("list") {
        for game in game_library_core::find::games() {
            println!("{game:?}");
        }
        return Ok(());
    }
    window::run()
}
