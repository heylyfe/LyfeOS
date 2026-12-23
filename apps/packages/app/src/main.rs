#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    #[cfg(windows)]
    let result = if std::env::args().nth(1).as_deref() == Some("my-pc") {
        packages_app::my_pc::run()
    } else {
        packages_app::window::run()
    };
    #[cfg(not(windows))]
    let result = Err::<(), _>("the Packages window needs Windows");
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("packages: {error}");
            ExitCode::FAILURE
        }
    }
}
