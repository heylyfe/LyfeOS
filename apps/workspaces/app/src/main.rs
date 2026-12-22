#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod opener;
#[cfg(windows)]
mod windows;

const USAGE: &str = "usage: workspaces [--open \"name\"]";

fn main() -> std::process::ExitCode {
    let mut args = std::env::args().skip(1);
    let open = match (args.next().as_deref(), args.next(), args.next()) {
        (None, ..) => Ok(None),
        (Some("--open"), Some(name), None) if !name.trim().is_empty() => Ok(Some(name)),
        _ => Err(USAGE.to_owned()),
    };
    #[cfg(windows)]
    let result = open.and_then(windows::run);
    #[cfg(not(windows))]
    let result = open.and_then(|_| Err("the Workspaces window needs Windows".into()));
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("workspaces: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
