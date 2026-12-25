//! Puts the taskbar of Windows away and brings it back, only with Windows' own
//! switch "Automatically hide the taskbar". So even when everything here
//! fails, it still comes out at the edge of the screen.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{
    OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE,
};
use windows_sys::Win32::UI::Shell as shell;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const HIDES: usize = shell::ABS_AUTOHIDE as usize;

fn data() -> shell::APPBARDATA {
    shell::APPBARDATA {
        cbSize: size_of::<shell::APPBARDATA>() as u32,
        ..Default::default()
    }
}

fn state() -> usize {
    unsafe { shell::SHAppBarMessage(shell::ABM_GETSTATE, &mut data()) }
}

fn set(state: usize) {
    let mut data = data();
    data.lParam = state as isize;
    unsafe { shell::SHAppBarMessage(shell::ABM_SETSTATE, &mut data) };
}

/// There only while the taskbar is away, with how it was before.
fn note() -> Option<PathBuf> {
    let folder = std::env::var_os("APPDATA")?;
    Some(Path::new(&folder).join(r"LyfeOS\Widgets\taskbar.txt"))
}

/// The note is written first: whatever happens next, the way back is known.
pub fn put() -> Result<(), String> {
    let note = note().ok_or("APPDATA is not set")?;
    if !note.exists() {
        daily_core::storage::atomic_write(&note, state().to_string().as_bytes())
            .map_err(|error| format!("The taskbar stays: {error}"))?;
    }
    guard()?;
    set(state() | HIDES);
    Ok(())
}

/// Does nothing when the taskbar is not away.
pub fn restore() {
    let Some(note) = note() else { return };
    let Ok(before) = std::fs::read_to_string(&note) else {
        return;
    };
    // An unreadable note must not leave it hidden.
    set(before.trim().parse().unwrap_or(0));
    let _ = std::fs::remove_file(note);
}

/// Starts a second program that waits for this one to end, however it ends.
/// It is started by one in between that stops at once, so that "End process
/// tree" does not end both.
fn guard() -> Result<(), String> {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if !STARTED.load(Ordering::Relaxed) {
        start(&["start-guard", &std::process::id().to_string()]).map_err(|error| {
            format!("The taskbar stays, because nothing could guard it: {error}")
        })?;
        STARTED.store(true, Ordering::Relaxed);
    }
    Ok(())
}

fn start(words: &[&str]) -> std::io::Result<()> {
    let mut program = Command::new(std::env::current_exe()?);
    let program = program.args(words).creation_flags(CREATE_NO_WINDOW);
    program.spawn().map(drop)
}

/// The commands that are not for people: `None` when `words` is not one.
pub fn command(words: &[String]) -> Option<Result<(), String>> {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words[..] {
        ["start-guard", id] => Some(start(&["guard", id]).map_err(|error| error.to_string())),
        ["guard", id] => {
            let id = id.parse().unwrap_or(0);
            unsafe {
                // Gone already: then there is nothing to wait for.
                let program = OpenProcess(PROCESS_SYNCHRONIZE, 0, id);
                if !program.is_null() {
                    WaitForSingleObject(program, INFINITE);
                    CloseHandle(program);
                }
            }
            restore();
            Some(Ok(()))
        }
        ["restore-taskbar"] => {
            restore();
            Some(Ok(()))
        }
        _ => None,
    }
}
