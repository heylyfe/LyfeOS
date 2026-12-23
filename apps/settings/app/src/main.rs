#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod system;
#[cfg(windows)]
mod windows;

use std::process::ExitCode;

const HELP: &str = "Settings of LyfeOS and Windows.

settings                      open the window
settings --flower             play the startup flower, then choose a wallpaper
settings --at-next-sign-in    play it once, the next time you sign in
settings --no-tracking        turn tracking and adverts in Windows off
settings --no-extras          remove Copilot, Widgets and other extras of Windows";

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
        ["--no-tracking"] => no_tracking(),
        ["--no-extras"] => system::remove_apps(&system::extras_here()),
        // Settings starts itself like this, as an administrator.
        ["--tracking", words @ ..] => system::apply_senders(&settings_app::tracking::parse(words)?),
        _ => Err(HELP.into()),
    }
}

/// For Setup: the same as the button on the Privacy page.
#[cfg(windows)]
fn no_tracking() -> Result<(), String> {
    let config = settings::PerUserConfigBackend::default_path().map_err(|e| e.to_string())?;
    let mut store = settings_app::open_store(&config, Box::new(system::ThisPc))?;
    settings_app::tracking::all_off(&mut store)?;
    let change: Vec<_> = system::senders_on()
        .into_iter()
        .map(|s| (s, false))
        .collect();
    if change.is_empty() || system::change_senders(std::ptr::null_mut(), &change)? {
        Ok(())
    } else {
        Err("Windows was not given permission".into())
    }
}
