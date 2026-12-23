//! What Arcade asks Windows to do. Nothing here touches a game's own files or
//! its running program.
#![allow(unsafe_code)]

use crate::find::users_value;
use crate::{graphics, Start};
use design_tokens::ui::win32::wide;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::System::Com::Urlmon::URLDownloadToFileW;
use windows_sys::Win32::System::Registry as reg;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const PREFERENCES: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";

/// Seconds since 1970.
pub fn now() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |time| time.as_secs())
}

/// Where Arcade keeps what the user changed.
pub fn saved_file() -> Result<PathBuf, String> {
    let folder = std::env::var_os("APPDATA").ok_or("APPDATA is not set")?;
    Ok(PathBuf::from(folder).join(r"LyfeOS\Arcade\arcade.json"))
}

/// Starts a game the way its launcher's own shortcut does.
pub fn start(start: &Start) -> Result<(), String> {
    let (file, arguments, folder) = match start {
        Start::Address(address) => (address, "", ""),
        Start::Program {
            exe,
            arguments,
            folder,
        } => {
            if !Path::new(exe).is_file() {
                return Err(format!("{exe} is not there any more"));
            }
            (exe, arguments.as_str(), folder.as_str())
        }
    };
    let (open, file, arguments) = (wide("open"), wide(file), wide(arguments));
    let folder = (!folder.is_empty()).then(|| wide(folder));
    let folder = folder.as_ref().map_or(null(), |folder| folder.as_ptr());
    let code = unsafe {
        ShellExecuteW(
            null_mut(),
            open.as_ptr(),
            file.as_ptr(),
            arguments.as_ptr(),
            folder,
            SW_SHOWNORMAL,
        )
    } as usize;
    match code {
        33.. => Ok(()),
        // SE_ERR_NOASSOC: nothing answers to this kind of address.
        31 => Err("Its launcher is not installed any more".into()),
        code => Err(format!("Windows could not start it (code {code})")),
    }
}

pub fn has_fast_card(exe: &str) -> bool {
    users_value(PREFERENCES, exe).is_some_and(|value| graphics::is_fast(&value))
}

/// For this user only. Off leaves the value as if it had never been there.
pub fn set_fast_card(exe: &str, fast: bool) -> Result<(), String> {
    let old = users_value(PREFERENCES, exe).unwrap_or_default();
    let (key, name) = (wide(PREFERENCES), wide(exe));
    let code = unsafe {
        match graphics::with_fast(&old, fast) {
            Some(value) => {
                let value = wide(&value);
                reg::RegSetKeyValueW(
                    reg::HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    reg::REG_SZ,
                    value.as_ptr().cast(),
                    value.len() as u32 * 2,
                )
            }
            None => reg::RegDeleteKeyValueW(reg::HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()),
        }
    };
    if has_fast_card(exe) == fast {
        return Ok(());
    }
    Err(std::io::Error::from_raw_os_error(code as i32).to_string())
}

/// A picture from the internet, kept on this PC so it is asked for only once.
pub fn picture_from(url: &str, name: &str) -> Option<String> {
    let folder = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"LyfeOS\Arcade\covers");
    let plain = |letter: char| letter.is_ascii_alphanumeric() || letter == '-';
    let name = name.replace(|letter| !plain(letter), "_");
    let file = folder.join(format!("{name}.jpg"));
    if !file.is_file() {
        std::fs::create_dir_all(&folder).ok()?;
        let new = folder.join(format!("{name}.new"));
        let (address, to) = (wide(url), wide(&new.to_string_lossy()));
        let none = null_mut();
        if unsafe { URLDownloadToFileW(none, address.as_ptr(), to.as_ptr(), 0, none) } != 0 {
            return None;
        }
        std::fs::rename(new, &file).ok()?;
    }
    Some(file.to_string_lossy().into_owned())
}
