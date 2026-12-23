//! The real machine: std file APIs, HKCU registry, and IShellLinkW
//! shortcuts. Documented Win32 APIs only; no elevation, no other hive.

use crate::host::{Host, RegValue};
use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteValueW, RegGetValueW, RegOpenKeyExW,
    RegQueryInfoKeyW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD,
    REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE, RRF_NOEXPAND, RRF_RT_ANY,
};
use windows::Win32::UI::Shell::{
    IShellLinkW, SHChangeNotify, ShellLink, SHCNE_ASSOCCHANGED, SHCNF_IDLIST,
};

#[derive(Debug, Default)]
pub struct SystemHost;

/// One Setup or Updates at a time. The lock file deletes itself when the
/// returned file is dropped.
pub fn lock() -> Result<std::fs::File, String> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
        .open(std::env::temp_dir().join("LyfeOS-Setup.lock"))
        .map_err(|_| "Setup is already running in another window.".to_owned())
}

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}

fn check(err: WIN32_ERROR) -> io::Result<()> {
    if err == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(err.0 as i32))
    }
}

fn com(e: windows::core::Error) -> io::Error {
    io::Error::other(e.to_string())
}

/// Opens an HKCU key; `Ok(None)` if it does not exist.
fn open(
    key: &str,
    access: windows::Win32::System::Registry::REG_SAM_FLAGS,
) -> io::Result<Option<HKEY>> {
    let mut hkey = HKEY::default();
    let k = wide(key);
    match unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(k.as_ptr()),
            None,
            access,
            &mut hkey,
        )
    } {
        ERROR_FILE_NOT_FOUND => Ok(None),
        err => check(err).map(|()| Some(hkey)),
    }
}

fn close(hkey: HKEY) {
    let _ = unsafe { RegCloseKey(hkey) };
}

/// Explorer re-reads associations and verbs only when told.
fn notify_shell(key: &str) {
    if key.starts_with("Software\\Classes\\") {
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    }
}

impl Host for SystemHost {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        fs::read(path)
    }

    fn write_new(&mut self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        file.write_all(bytes)?;
        file.sync_all()
    }

    fn exists(&self, path: &Path) -> bool {
        fs::symlink_metadata(path).is_ok()
    }

    fn remove_file(&mut self, path: &Path) -> io::Result<()> {
        fs::remove_file(path)
    }

    fn create_dir_all(&mut self, path: &Path) -> io::Result<()> {
        fs::create_dir_all(path)
    }

    fn remove_dir_if_empty(&mut self, path: &Path) -> io::Result<()> {
        match fs::remove_dir(path) {
            Err(e) if !matches!(e.kind(), ErrorKind::DirectoryNotEmpty | ErrorKind::NotFound) => {
                Err(e)
            }
            _ => Ok(()),
        }
    }

    fn remove_tree(&mut self, path: &Path) -> io::Result<()> {
        let meta = fs::symlink_metadata(path)?;
        if meta.is_symlink() {
            // Remove the link itself, never its target (directory links need remove_dir).
            fs::remove_file(path).or_else(|_| fs::remove_dir(path))
        } else if meta.is_dir() {
            // std's remove_dir_all does not follow junctions or symlinks.
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        }
    }

    fn list_dir(&self, path: &Path) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in fs::read_dir(path)? {
            names.push(entry?.file_name().to_string_lossy().into_owned());
        }
        names.sort();
        Ok(names)
    }

    fn append_line(&mut self, path: &Path, line: &str) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        file.write_all(format!("{line}\n").as_bytes())?;
        file.sync_all()
    }

    fn free_space(&self, path: &Path) -> Option<u64> {
        let existing = path.ancestors().find(|p| p.exists())?;
        let dir = wide(existing);
        let mut free = 0u64;
        unsafe { GetDiskFreeSpaceExW(PCWSTR(dir.as_ptr()), Some(&mut free), None, None) }.ok()?;
        Some(free)
    }

    fn reg_key_exists(&self, key: &str) -> io::Result<bool> {
        Ok(open(key, KEY_READ)?.map(close).is_some())
    }

    fn reg_get(&self, key: &str, name: &str) -> io::Result<Option<RegValue>> {
        let (k, n) = (wide(key), wide(name));
        let mut kind = REG_VALUE_TYPE::default();
        let mut size = 0u32;
        let query = |kind: &mut REG_VALUE_TYPE,
                     data: Option<*mut core::ffi::c_void>,
                     size: &mut u32| unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PCWSTR(k.as_ptr()),
                PCWSTR(n.as_ptr()),
                // REG_EXPAND_SZ stays unexpanded and unsupported, so a restore never changes its type.
                RRF_RT_ANY | RRF_NOEXPAND,
                Some(kind),
                data,
                Some(size),
            )
        };
        match query(&mut kind, None, &mut size) {
            ERROR_FILE_NOT_FOUND => return Ok(None),
            err => check(err)?,
        }
        let mut buf = vec![0u16; (size as usize).div_ceil(2) + 1];
        let mut size = (buf.len() * 2) as u32;
        check(query(&mut kind, Some(buf.as_mut_ptr().cast()), &mut size))?;
        match kind {
            REG_SZ => {
                let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                Ok(Some(RegValue::Sz(String::from_utf16_lossy(&buf[..len]))))
            }
            REG_DWORD => Ok(Some(RegValue::Dword(buf[0] as u32 | (buf[1] as u32) << 16))),
            // shortcut: only the two types Setup writes, extend if a feature needs more.
            _ => Err(io::Error::new(
                ErrorKind::InvalidData,
                format!("HKCU\\{key} {name}: unsupported value type"),
            )),
        }
    }

    fn reg_set(&mut self, key: &str, name: &str, value: &RegValue) -> io::Result<()> {
        let k = wide(key);
        let mut hkey = HKEY::default();
        check(unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(k.as_ptr()),
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut hkey,
                None,
            )
        })?;
        let n = wide(name);
        let result = match value {
            RegValue::Sz(s) => {
                let bytes: Vec<u8> = wide(s).iter().flat_map(|c| c.to_le_bytes()).collect();
                unsafe { RegSetValueExW(hkey, PCWSTR(n.as_ptr()), None, REG_SZ, Some(&bytes)) }
            }
            RegValue::Dword(d) => unsafe {
                RegSetValueExW(
                    hkey,
                    PCWSTR(n.as_ptr()),
                    None,
                    REG_DWORD,
                    Some(&d.to_le_bytes()),
                )
            },
        };
        close(hkey);
        check(result)?;
        notify_shell(key);
        Ok(())
    }

    fn reg_delete_value(&mut self, key: &str, name: &str) -> io::Result<()> {
        let Some(hkey) = open(key, KEY_WRITE)? else {
            return Ok(());
        };
        let n = wide(name);
        let result = unsafe { RegDeleteValueW(hkey, PCWSTR(n.as_ptr())) };
        close(hkey);
        if result != ERROR_FILE_NOT_FOUND {
            check(result)?;
        }
        notify_shell(key);
        Ok(())
    }

    fn reg_delete_key_if_empty(&mut self, key: &str) -> io::Result<()> {
        let Some(hkey) = open(key, KEY_READ)? else {
            return Ok(());
        };
        let (mut subkeys, mut values) = (0u32, 0u32);
        let result = unsafe {
            RegQueryInfoKeyW(
                hkey,
                None,
                None,
                None,
                Some(&mut subkeys),
                None,
                None,
                Some(&mut values),
                None,
                None,
                None,
                None,
            )
        };
        close(hkey);
        check(result)?;
        if subkeys == 0 && values == 0 {
            let k = wide(key);
            match unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr())) } {
                ERROR_FILE_NOT_FOUND => {}
                err => check(err)?,
            }
            notify_shell(key);
        }
        Ok(())
    }

    fn create_shortcut(&mut self, path: &Path, target: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let result = (|| -> windows::core::Result<()> {
            let link: IShellLinkW =
                unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)? };
            unsafe {
                link.SetPath(&HSTRING::from(target.as_os_str()))?;
                if let Some(dir) = target.parent() {
                    link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
                    let logo = dir.join(crate::LOGO_FILE);
                    if logo.is_file() {
                        link.SetIconLocation(&HSTRING::from(logo.as_os_str()), 0)?;
                    }
                }
                link.cast::<IPersistFile>()?
                    .Save(&HSTRING::from(path.as_os_str()), true)
            }
        })();
        if init.is_ok() {
            unsafe { CoUninitialize() };
        }
        result.map_err(com)
    }
}
