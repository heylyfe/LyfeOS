//! The key that stops Echo at once. It lives here and not in JARVIS, so it
//! works for every task and also when JARVIS does not run.

/// Runs `stop` on every press, for as long as this program runs.
#[cfg(windows)]
pub fn start(stop: impl Fn() + Send + 'static) {
    use hotkeys::{windows::take, Shortcut};
    use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

    let thread = std::thread::Builder::new().name("echo-stop-key".into());
    let started = thread.spawn(move || {
        match take(std::ptr::null_mut(), 1, Shortcut::FreezeEcho) {
            Ok(keys) => println!("Press {keys} to stop Echo at once."),
            Err(keys) => {
                eprintln!(
                    "Another app has {keys}, so it cannot stop Echo. Choose other keys in Settings, Shortcuts, then restart Echo. Esc twice still stops it."
                );
                return;
            }
        }
        let mut message = MSG::default();
        // SAFETY: reads this thread's own messages into a local.
        while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
            if message.message == WM_HOTKEY {
                stop();
            }
        }
    });
    if let Err(error) = started {
        eprintln!("The key that stops Echo could not start: {error}");
    }
}

#[cfg(not(windows))]
pub fn start(_stop: impl Fn() + Send + 'static) {}
