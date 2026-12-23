#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod windows;

fn main() -> std::process::ExitCode {
    let mut args = std::env::args_os().skip(1);
    let folder = args.next().map(std::path::PathBuf::from);
    let result = if args.next().is_some() {
        Err("usage: review [folder]".to_owned())
    } else {
        run(folder)
    };
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("review: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn run(folder: Option<std::path::PathBuf>) -> Result<(), String> {
    windows::run(folder)
}

#[cfg(not(windows))]
fn run(_: Option<std::path::PathBuf>) -> Result<(), String> {
    Err("the Review window needs Windows".into())
}
