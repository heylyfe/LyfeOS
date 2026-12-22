#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments
        .iter()
        .any(|arg| matches!(arg.as_str(), "--help" | "-h"))
    {
        println!("sandbox: open the LyfeOS Sandbox window on Windows");
        println!("Programs run as you, with limits, and kept out of your files unless you turn that off. This is not a full sandbox.");
        return ExitCode::SUCCESS;
    }
    #[cfg(windows)]
    if let Some((first, rest)) = arguments.split_first() {
        use sandbox_core::windows::{check, run_admin, ADMIN_ARGUMENT};
        let hidden = match first.as_str() {
            check::ARGUMENT => Some(check::attempt(rest)),
            ADMIN_ARGUMENT => Some(run_admin(rest)),
            _ => None,
        };
        if let Some(result) = hidden {
            return match result {
                Ok(()) => ExitCode::SUCCESS,
                Err(_) => ExitCode::FAILURE,
            };
        }
    }
    if !arguments.is_empty() {
        eprintln!("sandbox: unknown arguments; use --help");
        return ExitCode::FAILURE;
    }
    match launch() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sandbox: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn launch() -> Result<(), String> {
    sandbox_core::window::run()
}

#[cfg(not(windows))]
fn launch() -> Result<(), String> {
    println!("The Sandbox window is Windows-only; the sandbox-core tests run on this platform.");
    Ok(())
}
