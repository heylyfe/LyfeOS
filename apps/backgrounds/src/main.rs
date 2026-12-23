#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod flower;
#[cfg(windows)]
mod glyphs;
#[cfg(windows)]
mod photo;
#[cfg(windows)]
mod wallpaper;
#[cfg(windows)]
mod window;

use std::process::ExitCode;

const HELP: &str = "Backgrounds: LyfeOS pictures for the desktop and the lock screen.

backgrounds                      open the window
backgrounds --flower             play the startup flower, then open the window
backgrounds --at-next-sign-in    play it once, the next time you sign in";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args.iter().map(String::as_str).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("backgrounds: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn run(_: &[&str]) -> Result<(), String> {
    println!("{HELP}");
    Err("Backgrounds needs Windows".into())
}

#[cfg(windows)]
fn run(args: &[&str]) -> Result<(), String> {
    match args {
        [] => window::run(false),
        ["--flower"] => {
            flower::play()?;
            window::run(true)
        }
        ["--at-next-sign-in"] => flower::at_next_sign_in(),
        _ => Err(HELP.into()),
    }
}
