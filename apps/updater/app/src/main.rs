#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    #[cfg(windows)]
    let result = updates_app::windows::run();
    #[cfg(not(windows))]
    let result = Err::<(), _>("the Updates window needs Windows");
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("updates: {error}");
            ExitCode::FAILURE
        }
    }
}
