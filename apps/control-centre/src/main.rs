#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod draw;
#[cfg(windows)]
mod icons;
#[cfg(windows)]
mod radios;
#[cfg(windows)]
mod screens;
#[cfg(windows)]
mod windows;

fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    let result = windows::run();
    #[cfg(not(windows))]
    let result: Result<(), String> = Err("Control Centre needs Windows".into());
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("control-centre: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
