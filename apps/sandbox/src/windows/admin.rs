//! Admin mode. Some folders let only an administrator change who may open
//! them. For those a second copy of this app, started through the Windows
//! question, gives the container its entry, waits, and takes it away again.
//! The window and the programs in it never have administrator rights, and the
//! copy takes no orders after it has started.

use super::container::{places, Container, Held};
use super::{last_error, quote_arg, wide};
use crate::launcher::LaunchError;
use std::mem::{size_of, zeroed};
use std::path::{Path, PathBuf};
use std::ptr::null;
use std::sync::atomic::{AtomicU32, Ordering};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, ERROR_CANCELLED, HANDLE, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, OpenEventW, OpenProcess, SetEvent, WaitForMultipleObjects, EVENT_MODIFY_STATE,
    INFINITE, SYNCHRONIZATION_SYNCHRONIZE,
};
use windows_sys::Win32::UI::Shell::{
    ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
};

pub const ARGUMENT: &str = "--admin-permissions";

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

/// Keeps the permissions for as long as it lives.
pub(super) struct AdminHelp {
    stop: Handle,
}

impl Drop for AdminHelp {
    fn drop(&mut self) {
        unsafe {
            SetEvent(self.stop.0);
        }
    }
}

impl AdminHelp {
    /// Shows the Windows question and waits until the entries are there.
    pub(super) fn ask(container: &str, paths: &[(PathBuf, bool)]) -> Result<Self, LaunchError> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let own = std::process::id();
        let name = format!(
            "Local\\LyfeOS.Sandbox.{own}.{}",
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let (ready, stop) = (new_event(&name, "ready")?, new_event(&name, "stop")?);
        let mut words = vec![
            ARGUMENT.to_string(),
            name,
            own.to_string(),
            container.to_string(),
        ];
        for (path, write) in paths {
            words.push(if *write { "write" } else { "read" }.into());
            words.push(path.to_string_lossy().into_owned());
        }
        let words: Vec<_> = words.iter().map(|word| quote_arg(word)).collect();
        let program = std::env::current_exe()
            .map_err(|error| LaunchError::new("current_exe", error.to_string()))?;
        let (verb, file, parameters) = (
            wide("runas"),
            wide(&program.to_string_lossy()),
            wide(&words.join(" ")),
        );
        let mut info: SHELLEXECUTEINFOW = unsafe { zeroed() };
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = parameters.as_ptr();
        if unsafe { ShellExecuteExW(&mut info) } == 0 {
            return Err(if unsafe { GetLastError() } == ERROR_CANCELLED {
                LaunchError::new("admin", "you said no to the Windows question")
            } else {
                last_error("ShellExecuteExW")
            });
        }
        let help = Self { stop };
        let process = Handle(info.hProcess);
        let first = wait_any(&[ready.0, process.0], 120_000);
        if first == Some(0) {
            Ok(help)
        } else {
            Err(LaunchError::new(
                "admin",
                "Windows did not let the administrator part change that folder",
            ))
        }
    }
}

/// The administrator copy: `event name, parent, container, (read|write, path)...`.
pub fn run(arguments: &[String]) -> Result<(), String> {
    let [name, parent, container, paths @ ..] = arguments else {
        return Err("missing arguments".into());
    };
    if paths.is_empty() || paths.len() % 2 != 0 {
        return Err("missing paths".into());
    }
    let words = |error: LaunchError| error.to_string();
    let parent: u32 = parent.parse().map_err(|_| "not a process")?;
    let parent = Handle(unsafe { OpenProcess(SYNCHRONIZATION_SYNCHRONIZE, 0, parent) });
    let (ready, stop) = (
        open_event(name, "ready", EVENT_MODIFY_STATE),
        open_event(name, "stop", SYNCHRONIZATION_SYNCHRONIZE),
    );
    if [&parent, &ready, &stop]
        .iter()
        .any(|handle| handle.0.is_null())
    {
        return Err("Sandbox is not waiting for this".into());
    }
    let container = Container::named(container).map_err(words)?;
    let mut given = Vec::new();
    let result = (|| {
        for pair in paths.chunks_exact(2) {
            let path = Path::new(&pair[1]);
            let held = Held::open(path).map_err(words)?;
            // A link put there since would lead an administrator elsewhere.
            if held.path != path {
                return Err("the folder is not where it was".into());
            }
            let folder = if held.path.is_dir() {
                Some(path)
            } else {
                path.parent()
            };
            let folder = folder.unwrap_or(path).to_string_lossy();
            let write = pair[0] == "write";
            if (write || held.path.is_dir()) && places().too_wide(&folder).is_some() {
                return Err("that folder is too wide".to_string());
            }
            given.push(path);
            container.allow(path, write).map_err(words)?;
        }
        Ok(())
    })();
    if result.is_ok() {
        unsafe { SetEvent(ready.0) };
        wait_any(&[stop.0, parent.0], INFINITE);
    }
    // Take every entry away, also when one of them fails.
    let taken: Vec<_> = given.iter().map(|path| container.forbid(path)).collect();
    taken
        .into_iter()
        .collect::<Result<(), _>>()
        .map_err(words)?;
    result
}

fn event_name(name: &str, part: &str) -> Vec<u16> {
    wide(&format!("{name}.{part}"))
}

fn new_event(name: &str, part: &str) -> Result<Handle, LaunchError> {
    let event = unsafe { CreateEventW(null(), 1, 0, event_name(name, part).as_ptr()) };
    let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if event.is_null() {
        return Err(last_error("CreateEventW"));
    }
    let event = Handle(event);
    if existed {
        return Err(LaunchError::new("admin", "another program is in the way"));
    }
    Ok(event)
}

fn open_event(name: &str, part: &str, access: u32) -> Handle {
    Handle(unsafe { OpenEventW(access, 0, event_name(name, part).as_ptr()) })
}

/// Which of these happened first.
fn wait_any(handles: &[HANDLE], milliseconds: u32) -> Option<usize> {
    let count = handles.len() as u32;
    let first = unsafe { WaitForMultipleObjects(count, handles.as_ptr(), 0, milliseconds) };
    (first < WAIT_OBJECT_0 + count).then_some(first as usize)
}
