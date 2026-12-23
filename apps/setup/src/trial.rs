//! Try apps without installing them: the signed apps are copied to one
//! temporary folder, run with their settings and home folder inside it, and
//! deleted afterwards. Design: docs/setup/DESIGN.md, "Try before installing".
#![cfg_attr(not(windows), allow(dead_code))]

use crate::plan::{Action, Paths, Plan};
use std::io;
use std::path::{Path, PathBuf};

/// Apps that keep to their own window and their own files, so nothing they do
/// outlives the trial. Not here: apps that change Windows, watch what you do
/// (Clipboard, Screenshot) or start other programs (Launcher), because those
/// programs would inherit the trial's folders.
pub const TRIAL_APPS: [&str; 8] = [
    "calculator",
    "calendar",
    "clock",
    "media",
    "notepad",
    "notes",
    "sketch",
    "weather",
];

/// The one trial folder. Only one Setup runs at a time, so a folder that is
/// already there was left by a trial that was cut off.
pub struct Trial {
    root: PathBuf,
}

impl Trial {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn local(&self) -> PathBuf {
        self.root.join("AppData").join("Local")
    }

    fn roaming(&self) -> PathBuf {
        self.root.join("AppData").join("Roaming")
    }

    /// Where Setup puts the apps. The same layout as a real install, so they
    /// find each other.
    pub fn paths(&self) -> Paths {
        Paths {
            root: self.local().join("Programs").join("LyfeOS"),
            start_menu: self.root.join("AppData").join("Start Menu"),
        }
    }

    /// Turns an install plan for [`Trial::paths`] into one that writes files
    /// only: no registry value and no shortcut.
    pub fn files_only(plan: &mut Plan) {
        for unit in &mut plan.units {
            unit.actions
                .retain(|a| !matches!(a, Action::SetRegistry { .. } | Action::Shortcut { .. }));
        }
    }

    /// Moves what the user made (anything outside `AppData`) into a new
    /// folder `keep`, or `keep 2` and so on. `None` when there is nothing.
    fn keep_made(&self, keep: &Path) -> io::Result<Option<PathBuf>> {
        let mut made = Vec::new();
        for entry in std::fs::read_dir(&self.root)? {
            let path = entry?.path();
            if !path.ends_with("AppData") && has_file(&path)? {
                made.push(path);
            }
        }
        if made.is_empty() {
            return Ok(None);
        }
        let mut to = keep.to_path_buf();
        let mut number = 2;
        while to.exists() {
            let name = keep.file_name().unwrap_or_default().to_string_lossy();
            to = keep.with_file_name(format!("{name} {number}"));
            number += 1;
        }
        std::fs::create_dir_all(&to)?;
        for path in made {
            move_to(&path, &to.join(path.file_name().unwrap_or_default()))?;
        }
        Ok(Some(to))
    }

    /// Keeps what the user made, then deletes the trial folder. If keeping
    /// fails, nothing is deleted.
    fn clear(&self, keep: &Path) -> io::Result<Option<PathBuf>> {
        let kept = self.keep_made(keep)?;
        // Windows lets go of a program's file a moment after it ends.
        let mut tries = 0;
        while let Err(error) = std::fs::remove_dir_all(&self.root) {
            if error.kind() == io::ErrorKind::NotFound {
                break;
            }
            tries += 1;
            if tries == 20 {
                return Err(error);
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        Ok(kept)
    }
}

fn has_file(path: &Path) -> io::Result<bool> {
    if !std::fs::symlink_metadata(path)?.is_dir() {
        return Ok(true);
    }
    for entry in std::fs::read_dir(path)? {
        if has_file(&entry?.path())? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Documents can be on another drive, where a rename does not work.
fn move_to(from: &Path, to: &Path) -> io::Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            move_to(&entry.path(), &to.join(entry.file_name()))?;
        }
        return Ok(());
    }
    std::fs::copy(from, to).map(drop)
}

#[cfg(windows)]
mod windows_part {
    use super::*;
    use crate::running::Running;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };
    use windows::Win32::UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

    impl Trial {
        pub fn for_current_user() -> Self {
            Self::new(std::env::temp_dir().join("LyfeOS-try"))
        }

        /// A trial was cut off: its window was closed, or the PC went off.
        pub fn is_left_over(&self) -> bool {
            self.root.exists()
        }

        /// Starts one app that is already in the trial folder.
        pub fn start(&self, id: &str, exe: &str) -> Result<Child, String> {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let app = self.paths().app_root(id);
            let releases = app.join("releases");
            let release = std::fs::read_dir(&releases)
                .and_then(|mut found| found.next().ok_or(io::ErrorKind::NotFound)?)
                .map_err(|e| format!("{}: {e}", releases.display()))?;
            let exe = exe
                .split('/')
                .fold(release.path().join("payload"), |path, part| path.join(part));
            std::fs::create_dir_all(self.roaming()).map_err(|e| e.to_string())?;
            Command::new(&exe)
                .env("USERPROFILE", &self.root)
                .env("LOCALAPPDATA", self.local())
                .env("APPDATA", self.roaming())
                .current_dir(exe.parent().unwrap_or(&app))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                // Its own console: Ctrl+C in Setup's window is not for the app.
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| format!("{}: {e}", exe.display()))
        }

        /// Asks the trial's apps to close, ends the ones that are still open
        /// after `patience`, keeps what the user made and deletes the rest.
        /// Only programs that run from the trial folder are touched.
        pub fn end(&self, patience: Duration) -> Result<Option<PathBuf>, String> {
            for id in TRIAL_APPS {
                if let Some(app) = Running::find(&self.paths().app_root(id)) {
                    app.close(Duration::ZERO);
                }
            }
            let end = Instant::now() + patience;
            for program in programs_in(&self.root) {
                let handle = HANDLE(program.as_raw_handle());
                let left = end.saturating_duration_since(Instant::now());
                unsafe {
                    if WaitForSingleObject(handle, left.as_millis() as u32) != WAIT_OBJECT_0 {
                        let _ = TerminateProcess(handle, 1);
                        WaitForSingleObject(handle, 5000);
                    }
                }
            }
            let documents = documents().ok_or("Windows did not say where Documents is")?;
            self.clear(&documents.join("LyfeOS trial"))
                .map_err(|e| format!("{}: {e}", self.root.display()))
        }
    }

    fn documents() -> Option<PathBuf> {
        unsafe {
            let text = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None).ok()?;
            let path = text.to_string().ok().map(PathBuf::from);
            CoTaskMemFree(Some(text.0 as *const _));
            path
        }
    }

    fn programs_in(folder: &Path) -> Vec<OwnedHandle> {
        let Ok(folder) = folder.canonicalize() else {
            return Vec::new();
        };
        let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE;
        let mut found = Vec::new();
        unsafe {
            let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return found;
            };
            let list = OwnedHandle::from_raw_handle(list.0);
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut more = Process32FirstW(HANDLE(list.as_raw_handle()), &mut entry).is_ok();
            while more {
                if let Ok(handle) = OpenProcess(access, false, entry.th32ProcessID) {
                    let program = OwnedHandle::from_raw_handle(handle.0);
                    if crate::running::path(&program).is_some_and(|p| p.starts_with(&folder)) {
                        found.push(program);
                    }
                }
                more = Process32NextW(HANDLE(list.as_raw_handle()), &mut entry).is_ok();
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_user_made_is_kept_and_the_rest_goes() {
        let temp = tempfile::tempdir().unwrap();
        let trial = Trial::new(temp.path().join("try"));
        let keep = temp.path().join("Documents").join("LyfeOS trial");
        let settings = trial.local().join("LyfeOS");
        let empty = trial.root.join("Pictures");

        // Only settings and an empty folder: nothing to keep.
        std::fs::create_dir_all(&settings).unwrap();
        std::fs::create_dir_all(&empty).unwrap();
        std::fs::write(settings.join("config.json"), "{}").unwrap();
        assert_eq!(trial.clear(&keep).unwrap(), None);
        assert!(!trial.root.exists() && !keep.exists());

        // Two trials in a row never write over each other.
        for name in ["LyfeOS trial", "LyfeOS trial 2"] {
            let notes = trial.root.join("Documents").join("Notes");
            std::fs::create_dir_all(&notes).unwrap();
            std::fs::create_dir_all(&settings).unwrap();
            std::fs::write(notes.join("a.md"), name).unwrap();
            let kept = trial.clear(&keep).unwrap().unwrap();
            assert_eq!(kept, keep.with_file_name(name));
            let note = kept.join("Documents").join("Notes").join("a.md");
            assert_eq!(std::fs::read_to_string(note).unwrap(), name);
            assert!(!trial.root.exists());
        }
    }

    #[test]
    fn what_cannot_be_kept_is_not_deleted() {
        let temp = tempfile::tempdir().unwrap();
        let trial = Trial::new(temp.path().join("try"));
        std::fs::create_dir_all(&trial.root).unwrap();
        std::fs::write(trial.root.join("a.md"), "mine").unwrap();
        // The place to keep it is below a file, so no folder can be made.
        std::fs::write(temp.path().join("file"), "").unwrap();
        assert!(trial.clear(&temp.path().join("file").join("x")).is_err());
        assert!(trial.root.join("a.md").exists());
    }
}
