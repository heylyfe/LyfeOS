#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod windows;

use std::process::ExitCode;

fn main() -> ExitCode {
    #[cfg(windows)]
    let result = windows::run();
    #[cfg(not(windows))]
    let result = Err::<(), _>("the Settings window needs Windows");
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("settings: {error}");
            ExitCode::FAILURE
        }
    }
}
