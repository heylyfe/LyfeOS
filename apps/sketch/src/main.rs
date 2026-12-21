use sketch::{
    default_settings_path, load_settings, set_setting_from_str, LoadedSettings,
    SKETCH_AUTOSAVE_SECONDS, SKETCH_MEMORY_CAP_MB,
};
use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: sketch [file.ora | file.png] | sketch config show | sketch config path | sketch config set <key> <value>";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Sketch: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [] => run_host(None),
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
            println!("Saved {key}; restart Sketch to apply it.");
            print_config(&loaded);
            Ok(())
        }
        [path] if path != "config" => run_host(Some(PathBuf::from(path))),
        _ => Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, USAGE).into()),
    }
}

fn print_config(settings: &LoadedSettings) {
    println!(
        "{SKETCH_MEMORY_CAP_MB}={}",
        settings.sketch.memory_cap_bytes / (1024 * 1024)
    );
    println!(
        "{SKETCH_AUTOSAVE_SECONDS}={}",
        settings.sketch.autosave_seconds
    );
    println!("appearance.theme={}", settings.theme.as_str());
}

#[cfg(windows)]
fn run_host(file: Option<PathBuf>) -> Result<(), Box<dyn Error>> {
    sketch::run_windows(file)
}

#[cfg(not(windows))]
fn run_host(_file: Option<PathBuf>) -> Result<(), Box<dyn Error>> {
    eprintln!("Sketch's desktop front-end requires Windows 11; the headless core is tested on this platform.");
    Ok(())
}
