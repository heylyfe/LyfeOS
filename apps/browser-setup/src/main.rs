#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    #[cfg(windows)]
    let result = {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if args.is_empty() {
            browser_setup::windows::run()
        } else {
            // The window starts this program again, as administrator.
            browser_setup::Change::parse(&args)
                .and_then(|change| browser_setup::windows::apply(&change))
        }
    };
    #[cfg(not(windows))]
    let result = Err::<(), _>("Browser setup needs Windows");
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("browser-setup: {error}");
            ExitCode::FAILURE
        }
    }
}
