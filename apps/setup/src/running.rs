//! Closes an open app and opens it again, so that it changes to the version it
//! was just switched to. An app is asked as its own close button does, and
//! never ended by force: what is not saved is between the app and the user.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindow, GetWindowThreadProcessId, IsWindowVisible, PostMessageW,
    GW_OWNER, WM_CLOSE,
};

/// Long enough to answer "save this?".
const PATIENCE: Duration = Duration::from_secs(30);

/// The open windows and programs of one app, of any of its versions.
pub struct Running {
    windows: Vec<HWND>,
    programs: Vec<(u32, OwnedHandle)>,
    stays: bool,
}

/// Apps that an update leaves open, because closing them from outside would
/// lose something without a question or not end them.
const STAY: [&str; 10] = [
    "archive",    // stops extracting
    "automation", // stops recording or playing
    "clipboard",  // only hides
    "explorer",   // stops copying
    "media",      // stops playing
    "notes",      // open notes would not come back
    "screenshot", // drops what is being drawn
    "search",     // only hides
    "storage",    // stops scanning
    "updates",    // does the updating
];

impl Running {
    /// `None` when the app is not open. This program itself never counts.
    pub fn find(app_root: &Path) -> Option<Self> {
        let releases = app_root.join("releases").canonicalize().ok()?;
        let mut found = Self {
            windows: Vec::new(),
            programs: Vec::new(),
            stays: app_root
                .file_name()
                .is_some_and(|id| STAY.iter().any(|stay| id == *stay)),
        };
        for window in top_windows() {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
            if pid == std::process::id() || !(found.stays || closes_its_app(window)) {
                continue;
            }
            if !found.programs.iter().any(|(known, _)| *known == pid) {
                let Some(program) = open(pid) else { continue };
                if !path(&program).is_some_and(|path| path.starts_with(&releases)) {
                    continue;
                }
                found.programs.push((pid, program));
            }
            found.windows.push(window);
        }
        (!found.programs.is_empty()).then_some(found)
    }

    /// Whether an update leaves this app open. It changes when the user exits it.
    pub fn stays(&self) -> bool {
        self.stays
    }

    /// How many programs of this app run.
    pub fn count(&self) -> usize {
        self.programs.len()
    }

    /// Asks the app to close and waits for it. `false` when it stays open.
    pub fn close(&self, wait: Duration) -> bool {
        // A window behind its own question can't be used. Closing it from
        // outside would skip the answer.
        if self
            .windows
            .iter()
            .any(|window| !unsafe { IsWindowEnabled(*window) }.as_bool())
        {
            return false;
        }
        for window in &self.windows {
            // Fails when the window is gone already, which is fine.
            let _ = unsafe { PostMessageW(Some(*window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        let end = Instant::now() + wait;
        self.programs.iter().all(|(_, program)| {
            let left = end.saturating_duration_since(Instant::now());
            let handle = HANDLE(program.as_raw_handle());
            unsafe { WaitForSingleObject(handle, left.as_millis() as u32) == WAIT_OBJECT_0 }
        })
    }
}

/// What happened to an app that has a new version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeOver {
    /// It was not open, so there was nothing to do.
    NotOpen,
    OpenAgain,
    /// It runs the old version until the user closes it.
    StillOpen,
    /// It closed, but the new version did not start.
    Closed,
}

/// Closes an app that is open and opens it again.
pub fn change_over(app_root: &Path) -> ChangeOver {
    match Running::find(app_root) {
        None => ChangeOver::NotOpen,
        Some(app) if app.stays() || !app.close(PATIENCE) => ChangeOver::StillOpen,
        Some(_) if reopen(app_root).is_err() => ChangeOver::Closed,
        Some(_) => ChangeOver::OpenAgain,
    }
}

/// Opens the version that is active now, as the Start menu does.
pub fn reopen(app_root: &Path) -> io::Result<()> {
    // Not on our console: the app outlives it.
    Command::new(app_root.join("launch.exe"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
}

fn top_windows() -> Vec<HWND> {
    unsafe extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
        (*(list.0 as *mut Vec<HWND>)).push(window);
        true.into()
    }
    let mut windows = Vec::new();
    // It gives what it has, also when a window goes away meanwhile.
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut windows as isize)) };
    windows
}

/// A window with a close button, or the hidden main window of a tray app. Other
/// hidden windows belong to Windows' own parts inside the program.
fn closes_its_app(window: HWND) -> bool {
    unsafe {
        let mut class = [0; 64];
        let length = GetClassNameW(window, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..length]);
        let ours = class.starts_with("LyfeOS.");
        // Launcher's main window belongs to the shadow behind it.
        if ours && class.ends_with(".Window") {
            return true;
        }
        if GetWindow(window, GW_OWNER).is_ok_and(|owner| !owner.is_invalid()) {
            return false;
        }
        ours || IsWindowVisible(window).as_bool()
    }
}

fn open(pid: u32) -> Option<OwnedHandle> {
    let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
    let handle = unsafe { OpenProcess(access, false, pid) }.ok()?;
    Some(unsafe { OwnedHandle::from_raw_handle(handle.0) })
}

pub(crate) fn path(program: &OwnedHandle) -> Option<PathBuf> {
    let mut text = vec![0; 32_768];
    let mut length = text.len() as u32;
    let handle = HANDLE(program.as_raw_handle());
    let text_start = PWSTR(text.as_mut_ptr());
    unsafe { QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, text_start, &mut length) }
        .ok()?;
    PathBuf::from(String::from_utf16_lossy(&text[..length as usize]))
        .canonicalize()
        .ok()
}
