fn main() {
    if let Err(error) = run() {
        eprintln!("dictation: {error}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn run() -> Result<(), String> {
    Err("dictation requires Windows 11; platform-neutral tests run on this host".to_string())
}

#[cfg(windows)]
fn run() -> Result<(), String> {
    dictation::windows::run()
}
