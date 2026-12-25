#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod apps;
#[cfg(windows)]
mod away;
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod draw;
#[cfg(windows)]
mod picker;
#[cfg(windows)]
mod strip;
#[cfg(windows)]
mod windows;

fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    let result = {
        let words: Vec<String> = std::env::args().skip(1).collect();
        away::command(&words).unwrap_or_else(|| windows::run(&words))
    };
    #[cfg(not(windows))]
    let result: Result<(), String> = Err("Widgets needs Windows".into());
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("widgets: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
