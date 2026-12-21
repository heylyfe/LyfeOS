#[cfg(windows)]
fn main() {
    if let Err(error) = media::platform::run(std::env::args_os().nth(1).map(Into::into)) {
        eprintln!("Media: {error}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Media's interactive front-end requires Windows 11; the headless core is tested on this platform.");
}
