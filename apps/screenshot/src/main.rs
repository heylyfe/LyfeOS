use screenshot::{
    default_settings_path, load_settings, set_setting_from_str, LoadedSettings, OneShot,
};
use std::error::Error;
use std::process::ExitCode;

const USAGE: &str = "usage: screenshot [capture | capture text | config show | config path | config set <key> <value>]";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Screenshot: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [] => run_host(None),
        [command] if command == "capture" => run_host(Some(OneShot::Image)),
        [command, kind] if command == "capture" && kind == "text" => run_host(Some(OneShot::Text)),
        [flag] if flag == "--help" || flag == "-h" => {
            println!("{USAGE}");
            Ok(())
        }
        [command, action] if command == "config" && action == "show" => {
            print_config(&load_settings()?);
            Ok(())
        }
        [command, action] if command == "config" && action == "path" => {
            println!("{}", default_settings_path()?.display());
            Ok(())
        }
        [command, action, key, value] if command == "config" && action == "set" => {
            let path = default_settings_path()?;
            let loaded = set_setting_from_str(&path, key, value)?;
            println!("Saved {key}; restart Screenshot to apply it.");
            print_config(&loaded);
            Ok(())
        }
        _ => Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, USAGE).into()),
    }
}

fn print_config(settings: &LoadedSettings) {
    let config = &settings.screenshot;
    println!("screenshot.hotkey={}", config.hotkey);
    println!("screenshot.default_mode={}", config.default_mode.as_str());
    println!(
        "screenshot.save_folder={}",
        if config.save_folder.is_empty() {
            "<default>"
        } else {
            &config.save_folder
        }
    );
    println!("screenshot.auto_save={}", config.auto_save);
    println!("screenshot.sound={}", config.sound);
    println!("screenshot.notification={}", config.notification);
    println!("screenshot.annotate={}", config.annotate);
    println!(
        "screenshot.notepad_vault={}",
        if config.notepad_vault.is_empty() {
            "<Notepad default>"
        } else {
            &config.notepad_vault
        }
    );
    println!("notifications.enabled={}", settings.notifications.enabled);
}

#[cfg(windows)]
fn run_host(one_shot: Option<OneShot>) -> Result<(), Box<dyn Error>> {
    screenshot::run_windows(one_shot)
}

#[cfg(not(windows))]
fn run_host(_one_shot: Option<OneShot>) -> Result<(), Box<dyn Error>> {
    eprintln!("Screenshot's desktop front-end requires Windows 11; the headless core is tested on this platform.");
    Ok(())
}
