#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod windows;

fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    let result = windows::run();
    #[cfg(not(windows))]
    let result = Err::<(), _>("the Workspaces window needs Windows");
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("workspaces: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
