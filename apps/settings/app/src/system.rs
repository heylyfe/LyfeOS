//! The choices of `settings_app::prefs`, in Windows itself. Only calls that
//! Microsoft documents and numbers under this user's own registry key.
#![allow(unsafe_code)]

use design_tokens::ui::win32::{self, tell_settings_changed, wide};
use settings_app::prefs::{Call, Where, Windows};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Power as power;
use windows_sys::Win32::System::Registry as reg;
use windows_sys::Win32::System::SystemServices as services;
use windows_sys::Win32::UI::Accessibility as access;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows_sys::Win32::UI::Shell as shell;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

pub struct ThisPc;

fn error(code: u32) -> String {
    std::io::Error::from_raw_os_error(code as i32).to_string()
}

fn check(done: bool) -> Result<(), String> {
    if done {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error().to_string())
    }
}

impl Windows for ThisPc {
    fn get(&self, at: Where) -> Result<Option<u32>, String> {
        match at {
            Where::User(folder, names) => read(folder, names[0]),
            Where::Call(call) => ask(call).map(Some),
        }
    }

    fn set(&mut self, at: Where, number: u32) -> Result<(), String> {
        match at {
            Where::User(folder, names) => {
                for name in names {
                    write(folder, name, number)?;
                }
                // Taskbar, Explorer and Start read their part again.
                let look = folder.ends_with("Personalize");
                tell_settings_changed(if look {
                    "ImmersiveColorSet"
                } else {
                    "TraySettings"
                });
                Ok(())
            }
            Where::Call(call) => tell(call, number),
        }
    }
}

fn read(folder: &str, name: &str) -> Result<Option<u32>, String> {
    let (mut number, mut size) = (0_u32, size_of::<u32>() as u32);
    let code = unsafe {
        reg::RegGetValueW(
            reg::HKEY_CURRENT_USER,
            wide(folder).as_ptr(),
            wide(name).as_ptr(),
            reg::RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut number).cast(),
            &mut size,
        )
    };
    match code {
        ERROR_SUCCESS => Ok(Some(number)),
        ERROR_FILE_NOT_FOUND => Ok(None),
        code => Err(error(code)),
    }
}

fn write(folder: &str, name: &str, number: u32) -> Result<(), String> {
    let code = unsafe {
        reg::RegSetKeyValueW(
            reg::HKEY_CURRENT_USER,
            wide(folder).as_ptr(),
            wide(name).as_ptr(),
            reg::REG_DWORD,
            (&raw const number).cast(),
            size_of::<u32>() as u32,
        )
    };
    match code {
        ERROR_SUCCESS => Ok(()),
        code => Err(error(code)),
    }
}

/// Saved for the next sign-in, and every window is told.
const KEEP: u32 = ui::SPIF_UPDATEINIFILE | ui::SPIF_SENDCHANGE;

/// One number from `SystemParametersInfo`.
fn info(what: u32) -> Result<u32, String> {
    let mut number = 0_u32;
    let to: *mut c_void = (&raw mut number).cast();
    check(unsafe { ui::SystemParametersInfoW(what, 0, to, 0) } != 0)?;
    Ok(number)
}

/// Sets a number that Windows wants beside the question.
fn set_here(what: u32, number: u32) -> Result<(), String> {
    check(unsafe { ui::SystemParametersInfoW(what, number, null_mut(), KEEP) } != 0)
}

/// Sets a number that Windows wants in place of a pointer.
fn set_there(what: u32, number: u32) -> Result<(), String> {
    let number = number as usize as *mut c_void;
    check(unsafe { ui::SystemParametersInfoW(what, 0, number, KEEP) } != 0)
}

fn ask(call: Call) -> Result<u32, String> {
    match call {
        Call::PointerSpeed => info(ui::SPI_GETMOUSESPEED),
        Call::PointerPrecision => Ok(u32::from(pointer()?[2] != 0)),
        Call::WheelLines => info(ui::SPI_GETWHEELSCROLLLINES),
        Call::ScrollUnderPointer => info(ui::SPI_GETMOUSEWHEELROUTING),
        Call::MainButton => Ok(unsafe { ui::GetSystemMetrics(ui::SM_SWAPBUTTON) } as u32),
        Call::DoubleClickTime => Ok(unsafe { GetDoubleClickTime() }),
        Call::FindPointer => info(ui::SPI_GETMOUSESONAR),
        Call::KeyboardDelay => info(ui::SPI_GETKEYBOARDDELAY),
        Call::KeyboardSpeed => info(ui::SPI_GETKEYBOARDSPEED),
        Call::StickyShortcut => Ok(u32::from(sticky()?.dwFlags & access::SKF_HOTKEYACTIVE != 0)),
        Call::NotificationTime => info(ui::SPI_GETMESSAGEDURATION),
        Call::Animations => info(ui::SPI_GETCLIENTAREAANIMATION),
        Call::CaretWidth => info(ui::SPI_GETCARETWIDTH),
        Call::Snap => info(ui::SPI_GETWINARRANGING),
        Call::FileEndings => Ok(files(shell::SSF_SHOWEXTENSIONS, SHOW_ENDINGS, None)),
        Call::HiddenFiles => Ok(files(shell::SSF_SHOWALLOBJECTS, SHOW_HIDDEN, None)),
        Call::HideDesktopIcons => Ok(files(shell::SSF_HIDEICONS, HIDE_ICONS, None)),
        Call::HideTaskbar => {
            let state = unsafe { shell::SHAppBarMessage(shell::ABM_GETSTATE, &mut bar()) };
            Ok(u32::from(state as u32 & shell::ABS_AUTOHIDE != 0))
        }
        Call::LightOrDark => Ok(u32::from(win32::apps_use_light_theme())),
        Call::ScreenOff => plan(&services::GUID_VIDEO_SUBGROUP, &SCREEN, None),
        Call::Sleep => plan(&services::GUID_SLEEP_SUBGROUP, &SLEEP, None),
    }
}

fn tell(call: Call, number: u32) -> Result<(), String> {
    match call {
        Call::PointerSpeed => set_there(ui::SPI_SETMOUSESPEED, number),
        Call::PointerPrecision => {
            // The two distances are the ones Windows' own switch writes.
            let mut values = if number == 0 { [0, 0, 0] } else { [6, 10, 1] };
            let from: *mut c_void = (&raw mut values).cast();
            check(unsafe { ui::SystemParametersInfoW(ui::SPI_SETMOUSE, 0, from, KEEP) } != 0)
        }
        Call::WheelLines => set_here(ui::SPI_SETWHEELSCROLLLINES, number),
        Call::ScrollUnderPointer => set_there(ui::SPI_SETMOUSEWHEELROUTING, number),
        Call::MainButton => set_here(ui::SPI_SETMOUSEBUTTONSWAP, number),
        Call::DoubleClickTime => set_here(ui::SPI_SETDOUBLECLICKTIME, number),
        Call::FindPointer => set_there(ui::SPI_SETMOUSESONAR, number),
        Call::KeyboardDelay => set_here(ui::SPI_SETKEYBOARDDELAY, number),
        Call::KeyboardSpeed => set_here(ui::SPI_SETKEYBOARDSPEED, number),
        Call::StickyShortcut => {
            let mut keys = sticky()?;
            if number == 0 {
                keys.dwFlags &= !access::SKF_HOTKEYACTIVE;
            } else {
                keys.dwFlags |= access::SKF_HOTKEYACTIVE;
            }
            let (size, from) = (keys.cbSize, (&raw mut keys).cast());
            let done =
                unsafe { ui::SystemParametersInfoW(ui::SPI_SETSTICKYKEYS, size, from, KEEP) };
            check(done != 0)
        }
        Call::NotificationTime => set_there(ui::SPI_SETMESSAGEDURATION, number),
        Call::Animations => set_there(ui::SPI_SETCLIENTAREAANIMATION, number),
        Call::CaretWidth => set_there(ui::SPI_SETCARETWIDTH, number),
        Call::Snap => set_here(ui::SPI_SETWINARRANGING, number),
        Call::FileEndings => {
            files(shell::SSF_SHOWEXTENSIONS, SHOW_ENDINGS, Some(number));
            Ok(())
        }
        Call::HiddenFiles => {
            files(shell::SSF_SHOWALLOBJECTS, SHOW_HIDDEN, Some(number));
            Ok(())
        }
        Call::HideDesktopIcons => {
            files(shell::SSF_HIDEICONS, HIDE_ICONS, Some(number));
            Ok(())
        }
        Call::HideTaskbar => {
            let mut bar = bar();
            // The other bit is "always on top", which Windows ignores since 7.
            bar.lParam = if number == 0 {
                0
            } else {
                shell::ABS_AUTOHIDE as isize
            };
            unsafe { shell::SHAppBarMessage(shell::ABM_SETSTATE, &mut bar) };
            Ok(())
        }
        Call::LightOrDark => win32::set_windows_mode(number != 0),
        Call::ScreenOff => plan(&services::GUID_VIDEO_SUBGROUP, &SCREEN, Some(number)).map(|_| ()),
        Call::Sleep => plan(&services::GUID_SLEEP_SUBGROUP, &SLEEP, Some(number)).map(|_| ()),
    }
}

/// Two distances and whether fast moves go further.
fn pointer() -> Result<[i32; 3], String> {
    let mut values = [0_i32; 3];
    let to: *mut c_void = (&raw mut values).cast();
    check(unsafe { ui::SystemParametersInfoW(ui::SPI_GETMOUSE, 0, to, 0) } != 0)?;
    Ok(values)
}

fn sticky() -> Result<access::STICKYKEYS, String> {
    let mut keys = access::STICKYKEYS {
        cbSize: size_of::<access::STICKYKEYS>() as u32,
        dwFlags: 0,
    };
    let (size, to) = (keys.cbSize, (&raw mut keys).cast());
    check(unsafe { ui::SystemParametersInfoW(ui::SPI_GETSTICKYKEYS, size, to, 0) } != 0)?;
    Ok(keys)
}

fn bar() -> shell::APPBARDATA {
    shell::APPBARDATA {
        cbSize: size_of::<shell::APPBARDATA>() as u32,
        ..unsafe { zeroed() }
    }
}

/// Bits of `SHELLSTATE`, counted in shlobj_core.h.
const SHOW_HIDDEN: i32 = 1 << 0;
const SHOW_ENDINGS: i32 = 1 << 1;
const HIDE_ICONS: i32 = 1 << 12;

/// Asks Explorer for one of its switches, or sets it. Explorer updates itself.
fn files(which: u32, bit: i32, set: Option<u32>) -> u32 {
    unsafe {
        let mut state: shell::SHELLSTATEA = zeroed();
        if let Some(number) = set {
            state._bitfield1 = if number == 0 { 0 } else { bit };
        }
        shell::SHGetSetSettings(&mut state, which, i32::from(set.is_some()));
        u32::from(state._bitfield1 & bit != 0)
    }
}

const SCREEN: GUID = services::GUID_VIDEO_POWERDOWN_TIMEOUT;
const SLEEP: GUID = services::GUID_STANDBY_TIMEOUT;

/// One time of the power plan in use, in minutes, on mains power.
fn plan(group: &GUID, which: &GUID, set: Option<u32>) -> Result<u32, String> {
    let ok = |code: u32| {
        if code == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(error(code))
        }
    };
    unsafe {
        let mut active: *mut GUID = null_mut();
        ok(power::PowerGetActiveScheme(null_mut(), &mut active))?;
        let scheme = *active;
        windows_sys::Win32::Foundation::LocalFree(active.cast());
        if let Some(minutes) = set {
            let seconds = minutes * 60;
            ok(power::PowerWriteACValueIndex(
                null_mut(),
                &scheme,
                group,
                which,
                seconds,
            ))?;
            ok(power::PowerSetActiveScheme(null_mut(), &scheme))?;
        }
        let mut seconds = 0;
        ok(power::PowerReadACValueIndex(
            null_mut(),
            &scheme,
            group,
            which,
            &mut seconds,
        ))?;
        // Half a minute still counts as one, since 0 means never.
        Ok(seconds.div_ceil(60))
    }
}

/// An app that opens at sign-in, from this user's Run key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Startup {
    pub name: String,
    pub on: bool,
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Task Manager and Windows Settings keep their switch for each one.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

pub fn startup_apps() -> Vec<Startup> {
    let mut found = Vec::new();
    unsafe {
        let mut key = null_mut();
        let path = wide(RUN);
        if reg::RegOpenKeyExW(
            reg::HKEY_CURRENT_USER,
            path.as_ptr(),
            0,
            reg::KEY_READ,
            &mut key,
        ) != ERROR_SUCCESS
        {
            return found;
        }
        for index in 0.. {
            let mut name = [0_u16; 512];
            let mut length = name.len() as u32;
            let code = reg::RegEnumValueW(
                key,
                index,
                name.as_mut_ptr(),
                &mut length,
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            if code != ERROR_SUCCESS {
                break;
            }
            let name = String::from_utf16_lossy(&name[..length as usize]);
            if !name.is_empty() {
                let on = is_approved(&name);
                found.push(Startup { name, on });
            }
        }
        reg::RegCloseKey(key);
    }
    found.sort_by_key(|app| app.name.to_lowercase());
    found
}

/// Twelve bytes; an odd first one is off. Nothing at all is on.
fn is_approved(name: &str) -> bool {
    let (mut bytes, mut size) = ([0_u8; 64], 64_u32);
    let code = unsafe {
        reg::RegGetValueW(
            reg::HKEY_CURRENT_USER,
            wide(APPROVED).as_ptr(),
            wide(name).as_ptr(),
            reg::RRF_RT_REG_BINARY,
            null_mut(),
            bytes.as_mut_ptr().cast(),
            &mut size,
        )
    };
    code != ERROR_SUCCESS || bytes[0] & 1 == 0
}

/// The app stays installed and in the list, as with Task Manager's switch.
pub fn let_start(name: &str, on: bool) -> Result<(), String> {
    let mut bytes = [0_u8; 12];
    bytes[0] = if on { 2 } else { 3 };
    let code = unsafe {
        reg::RegSetKeyValueW(
            reg::HKEY_CURRENT_USER,
            wide(APPROVED).as_ptr(),
            wide(name).as_ptr(),
            reg::REG_BINARY,
            bytes.as_ptr().cast(),
            bytes.len() as u32,
        )
    };
    match code {
        ERROR_SUCCESS => Ok(()),
        code => Err(error(code)),
    }
}
