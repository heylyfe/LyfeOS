//! Starts programs, files and web pages for real. Nothing goes through a
//! command line, and nothing is ever started as administrator.
#![allow(unsafe_code)]

use design_tokens::ui::win32::wide;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr::{null, null_mut};
use windows_sys::Win32::System::Com;
use windows_sys::Win32::UI::Shell::{AssocIsDangerous, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use workspaces_core::{web_page, Opener, StoredApp};

/// Windows says this when a program asks for administrator rights.
const ERROR_ELEVATION_REQUIRED: i32 = 740;

pub struct WindowsOpener;

impl Opener for WindowsOpener {
    fn app(&mut self, app: &StoredApp, with: Option<&str>) -> Result<(), String> {
        if let Some(id) = &app.app_id {
            let plain = |c: char| c.is_ascii_alphanumeric() || "._-!".contains(c);
            if !id.contains('!') || !id.chars().all(plain) {
                return Err("its Store name looks wrong. Save the windows again".into());
            }
            let windows = std::env::var_os("WINDIR").ok_or("WINDIR is not set")?;
            let mut explorer = Command::new(Path::new(&windows).join("explorer.exe"));
            return start(explorer.arg(format!(r"shell:AppsFolder\{id}")));
        }
        let exe = Path::new(&app.exe);
        if !exe.is_file() {
            return Err("it is no longer in that place. Save the windows again".into());
        }
        let mut command = Command::new(exe);
        if let Some(folder) = exe.parent() {
            command.current_dir(folder);
        }
        if let Some(with) = with {
            // So a value can never be read as an option.
            if !web_page(with) && !Path::new(with).exists() {
                return Err(format!("{with} was not found"));
            }
            command.arg(with);
        }
        start(&mut command)
    }

    fn terminal(&mut self, _: &str) -> Result<(), String> {
        Err("this window cannot open Terminal sessions yet".into())
    }

    fn path(&mut self, path: &str) -> Result<(), String> {
        open_path(Path::new(path))
    }

    fn pages(&mut self, pages: &[String]) -> Result<(), String> {
        let brave = brave().ok_or("Brave is not installed")?;
        start(Command::new(brave).arg("--new-window").args(pages))
    }

    fn agent(&mut self, _: &str) -> Result<(), String> {
        Err("this window cannot give Echo tasks yet".into())
    }
}

/// Opens a folder, or a file in the app that Windows uses for it.
pub fn open_path(path: &Path) -> Result<(), String> {
    if !path.is_absolute() || !path.exists() {
        return Err("it was not found".into());
    }
    let text = wide(&path.to_string_lossy());
    unsafe {
        if path.is_file() && AssocIsDangerous(text.as_ptr()) != 0 {
            return Err("this kind of file can run code, so open it yourself".into());
        }
        // Some file types are opened by code that needs this.
        let how = Com::COINIT_APARTMENTTHREADED | Com::COINIT_DISABLE_OLE1DDE;
        let ready = Com::CoInitializeEx(null(), how as u32);
        let verb = wide("open");
        let (verb, file) = (verb.as_ptr(), text.as_ptr());
        let done = ShellExecuteW(null_mut(), verb, file, null(), null(), SW_SHOWNORMAL);
        if ready >= 0 {
            Com::CoUninitialize();
        }
        if done as usize > 32 {
            Ok(())
        } else {
            Err("Windows has no app for it".into())
        }
    }
}

fn start(command: &mut Command) -> Result<(), String> {
    let quiet = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match quiet.spawn() {
        Ok(_) => Ok(()),
        Err(error) if error.raw_os_error() == Some(ERROR_ELEVATION_REQUIRED) => {
            Err("it needs administrator rights, so start it yourself".into())
        }
        Err(error) => Err(error.to_string()),
    }
}

fn brave() -> Option<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|root| PathBuf::from(root).join(r"BraveSoftware\Brave-Browser\Application\brave.exe"))
        .find(|path| path.is_file())
}
