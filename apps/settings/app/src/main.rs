#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod system;
#[cfg(windows)]
mod windows;

use std::process::ExitCode;

const HELP: &str = "Settings of LyfeOS and Windows.

settings                      open the window
settings --flower             play the startup flower, then choose a wallpaper
settings --at-next-sign-in    play it once, the next time you sign in";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args.iter().map(String::as_str).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("settings: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn run(_: &[&str]) -> Result<(), String> {
    println!("{HELP}");
    Err("the Settings window needs Windows".into())
}

#[cfg(windows)]
fn run(args: &[&str]) -> Result<(), String> {
    use backgrounds_core::flower;
    match args {
        [] => windows::run(false),
        ["--flower"] => {
            flower::play()?;
            windows::run(true)
        }
        ["--at-next-sign-in"] => flower::at_next_sign_in(),
        _ => Err(HELP.into()),
    }
}
