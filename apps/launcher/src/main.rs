#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    #[cfg(all(windows, feature = "search-adapter"))]
    {
        launcher_core::win32::run(std::env::args().skip(1))
    }
    #[cfg(not(all(windows, feature = "search-adapter")))]
    {
        eprintln!("Launcher's overlay requires Windows; the headless core tests run on Linux");
        std::process::ExitCode::FAILURE
    }
}
