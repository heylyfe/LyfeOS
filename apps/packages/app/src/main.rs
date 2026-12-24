#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    #[cfg(windows)]
    let result = {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        match args.iter().map(|arg| arg.to_str()).collect::<Vec<_>>()[..] {
            // For Recovery, when someone moves to a new Windows.
            [Some("my-pc"), Some("save"), _] => packages_app::my_pc::save(args[2].as_ref()),
            [Some("my-pc"), _] => packages_app::my_pc::run(Some(args[1].clone().into())),
            [Some("my-pc")] => packages_app::my_pc::run(None),
            _ => packages_app::window::run(),
        }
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
