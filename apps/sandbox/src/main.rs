#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments
        .iter()
        .any(|arg| matches!(arg.as_str(), "--help" | "-h"))
    {
        println!("sandbox: open the LyfeOS Sandbox window on Windows");
        println!("Programs run as the current user. Only Job Object limits and stop are available; this is not full isolation.");
        return ExitCode::SUCCESS;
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
