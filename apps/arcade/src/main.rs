#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod window;

use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("arcade: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn run() -> Result<(), String> {
    Err("Arcade needs Windows".into())
}

#[cfg(windows)]
fn run() -> Result<(), String> {
    if std::env::args().nth(1).as_deref() == Some("list") {
        for game in arcade_core::find::games() {
            println!("{game:?}");
        }
        return Ok(());
    }
    window::run()
}
