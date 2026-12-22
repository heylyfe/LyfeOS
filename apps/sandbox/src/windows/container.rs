//! File protection with a Windows AppContainer: a program in one can open
//! only what names its container, plus Windows and Program Files (read only).
//! Making a container needs no administrator rights. Letting it into a folder
//! changes that folder's permissions, which are put back afterwards.

use super::{last_error, wide};
use crate::files::Places;
use crate::launcher::LaunchError;
use crate::tools::sha256_hex;
use std::ffi::{c_void, OsString};
use std::fs::{File, OpenOptions};
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, LocalFree, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, HANDLE,
};
use windows_sys::Win32::Security::Authorization::{
    GetNamedSecurityInfoW, SetEntriesInAclW, SetNamedSecurityInfoW, EXPLICIT_ACCESS_W,
    GRANT_ACCESS, REVOKE_ACCESS, SE_FILE_OBJECT, TRUSTEE_IS_SID,
};
use windows_sys::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};
use windows_sys::Win32::Security::{
    CreateWellKnownSid, FreeSid, GetTokenInformation, TokenIsAppContainer,
    WinCapabilityInternetClientSid, ACL, DACL_SECURITY_INFORMATION, NO_INHERITANCE, PSID,
    SECURITY_CAPABILITIES, SID_AND_ATTRIBUTES, SUB_CONTAINERS_AND_OBJECTS_INHERIT, TOKEN_QUERY,
};
use windows_sys::Win32::Storage::FileSystem::{
    GetDriveTypeW, GetFinalPathNameByHandleW, GetLogicalDrives, GetVolumeInformationW, DELETE,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, READ_CONTROL,
};
use windows_sys::Win32::System::Diagnostics::Debug::{SetThreadErrorMode, SEM_FAILCRITICALERRORS};
use windows_sys::Win32::System::Threading::{
    DeleteProcThreadAttributeList, InitializeProcThreadAttributeList, OpenProcessToken,
    UpdateProcThreadAttribute, LPPROC_THREAD_ATTRIBUTE_LIST,
    PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
};

const PREFIX: &str = "LyfeOS.Sandbox.";
const FILE_PERSISTENT_ACLS: u32 = 0x8;
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const SE_GROUP_ENABLED: u32 = 0x4;

pub(super) struct Container {
    pub(super) name: String,
    sid: PSID,
}

impl Drop for Container {
    fn drop(&mut self) {
        unsafe {
            FreeSid(self.sid);
        }
    }
}

impl Container {
    /// The same folder always gets the same container, so a permission that a
    /// crash left behind only ever helps a program back into its own folder.
    pub(super) fn for_folder(folder: &str) -> Result<Self, LaunchError> {
        let hash = sha256_hex(folder.to_lowercase().as_bytes());
        let name = format!("{PREFIX}{}", &hash[..32]);
        let (wide_name, title) = (wide(&name), wide("Sandbox"));
        let mut sid = null_mut();
        // Windows starts nothing in a container without a profile.
        let made = unsafe {
            CreateAppContainerProfile(
                wide_name.as_ptr(),
                title.as_ptr(),
                title.as_ptr(),
                null(),
                0,
                &mut sid,
            )
        };
        if made as u32 == 0x8007_0000 | ERROR_ALREADY_EXISTS {
            return Self::named(&name);
        }
        checked("CreateAppContainerProfile", made)?;
        Ok(Self { name, sid })
    }

    /// Only names that this app makes.
    pub(super) fn named(name: &str) -> Result<Self, LaunchError> {
        if !name.starts_with(PREFIX) {
            return Err(LaunchError::new("container", "not a Sandbox container"));
        }
        let mut sid = null_mut();
        let found =
            unsafe { DeriveAppContainerSidFromAppContainerName(wide(name).as_ptr(), &mut sid) };
        checked("DeriveAppContainerSidFromAppContainerName", found)?;
        Ok(Self {
            name: name.into(),
            sid,
        })
    }

    /// Lets the container read and run, or also change, what is at `path`.
    pub(super) fn allow(&self, path: &Path, write: bool) -> Result<(), LaunchError> {
        let read = FILE_GENERIC_READ | FILE_GENERIC_EXECUTE;
        let access = if write {
            read | FILE_GENERIC_WRITE | DELETE
        } else {
            read
        };
        self.set_entry(path, access, true)
    }

    /// Takes back what `allow` gave.
    pub(super) fn forbid(&self, path: &Path) -> Result<(), LaunchError> {
        self.set_entry(path, 0, false)
    }

    // shortcut: Windows walks the whole folder and the window waits for it;
    // move it to a thread if large folders turn out to be slow.
    fn set_entry(&self, path: &Path, access: u32, allow: bool) -> Result<(), LaunchError> {
        let held = Held::open(path)?;
        let name = wide(&held.path.to_string_lossy());
        let mut current: *mut ACL = null_mut();
        let mut descriptor = Local(null_mut());
        win32("GetNamedSecurityInfoW", unsafe {
            GetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                &mut current,
                null_mut(),
                &mut descriptor.0,
            )
        })?;
        let mut entry: EXPLICIT_ACCESS_W = unsafe { zeroed() };
        entry.grfAccessPermissions = access;
        entry.grfAccessMode = if allow { GRANT_ACCESS } else { REVOKE_ACCESS };
        entry.grfInheritance = if held.path.is_dir() {
            SUB_CONTAINERS_AND_OBJECTS_INHERIT
        } else {
            NO_INHERITANCE
        };
        entry.Trustee.TrusteeForm = TRUSTEE_IS_SID;
        entry.Trustee.ptstrName = self.sid.cast();
        let mut updated: *mut ACL = null_mut();
        let made = unsafe { SetEntriesInAclW(1, &entry, current, &mut updated) };
        let updated = Local(updated.cast());
        win32("SetEntriesInAclW", made)?;
        win32("SetNamedSecurityInfoW", unsafe {
            SetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                updated.0.cast(),
                null(),
            )
        })
    }
}

/// A file or folder that nobody can swap for another while this is kept.
pub(super) struct Held {
    _file: File,
    /// Where it really is, links followed.
    pub(super) path: PathBuf,
}

impl Held {
    pub(super) fn open(path: &Path) -> Result<Self, LaunchError> {
        let failed = |error: std::io::Error| {
            LaunchError::os("open", error.raw_os_error().unwrap_or(0), error.to_string())
        };
        let file = OpenOptions::new()
            .access_mode(READ_CONTROL)
            // Not FILE_SHARE_DELETE: that would allow renaming it.
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)
            .map_err(failed)?;
        // Asked of the open file, so it cannot be a different one by now.
        let mut real = vec![0u16; 32_768];
        let length = unsafe {
            GetFinalPathNameByHandleW(file.as_raw_handle(), real.as_mut_ptr(), 32_768, 0)
        } as usize;
        if length == 0 || length >= real.len() {
            return Err(last_error("GetFinalPathNameByHandleW"));
        }
        let path = OsString::from_wide(&real[..length]).into();
        Ok(Self { _file: file, path })
    }
}

/// What `CreateProcessW` needs to start a program in a container.
pub(super) struct StartList {
    list: Vec<usize>,
    // `list` points into these two.
    _capabilities: Box<SECURITY_CAPABILITIES>,
    _internet: Box<(SID_AND_ATTRIBUTES, [u32; 17])>,
}

impl StartList {
    pub(super) fn new(container: &Container) -> Result<Self, LaunchError> {
        // Going online stays possible: this protects files, not the internet.
        let mut internet: Box<(SID_AND_ATTRIBUTES, [u32; 17])> = Box::new(unsafe { zeroed() });
        let mut length = size_of::<[u32; 17]>() as u32;
        let sid: PSID = internet.1.as_mut_ptr().cast();
        if unsafe {
            CreateWellKnownSid(WinCapabilityInternetClientSid, null_mut(), sid, &mut length)
        } == 0
        {
            return Err(last_error("CreateWellKnownSid"));
        }
        internet.0.Sid = sid;
        internet.0.Attributes = SE_GROUP_ENABLED;
        let capabilities = Box::new(SECURITY_CAPABILITIES {
            AppContainerSid: container.sid,
            Capabilities: &mut internet.0,
            CapabilityCount: 1,
            Reserved: 0,
        });
        let mut size = 0;
        unsafe { InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut size) };
        let mut list = vec![0usize; size.div_ceil(size_of::<usize>())];
        if unsafe { InitializeProcThreadAttributeList(list.as_mut_ptr().cast(), 1, 0, &mut size) }
            == 0
        {
            return Err(last_error("InitializeProcThreadAttributeList"));
        }
        let mut start = Self {
            list,
            _capabilities: capabilities,
            _internet: internet,
        };
        let value: *const SECURITY_CAPABILITIES = &*start._capabilities;
        if unsafe {
            UpdateProcThreadAttribute(
                start.pointer(),
                0,
                PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize,
                value.cast(),
                size_of::<SECURITY_CAPABILITIES>(),
                null_mut(),
                null(),
            )
        } == 0
        {
            return Err(last_error("UpdateProcThreadAttribute"));
        }
        Ok(start)
    }

    pub(super) fn pointer(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        self.list.as_mut_ptr().cast()
    }
}

impl Drop for StartList {
    fn drop(&mut self) {
        unsafe { DeleteProcThreadAttributeList(self.pointer()) };
    }
}

/// Asks Windows whether a process that has not run yet is in a container.
pub(super) fn is_contained(process: HANDLE) -> bool {
    let (mut token, mut contained, mut length) = (null_mut(), 0u32, 0u32);
    unsafe {
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let asked = GetTokenInformation(
            token,
            TokenIsAppContainer,
            (&mut contained as *mut u32).cast(),
            4,
            &mut length,
        );
        CloseHandle(token);
        asked != 0 && contained != 0
    }
}

pub(super) fn places() -> Places {
    let folder = |name: &str| std::env::var(name).unwrap_or_default();
    Places {
        home: folder("USERPROFILE"),
        system: ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)"]
            .map(folder)
            .into(),
    }
}

/// Drives whose file system keeps no permissions (USB sticks, mostly), so
/// nothing on them can be protected.
pub fn unprotected_drives() -> Vec<String> {
    let present = unsafe { GetLogicalDrives() };
    let mut before = 0;
    // An empty card reader must not open an error window.
    unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, &mut before) };
    let open = (0..26u8)
        .filter(|index| present & (1 << index) != 0)
        .map(|index| format!("{}:", char::from(b'A' + index)))
        .filter(|drive| {
            let root = wide(&format!("{drive}\\"));
            let mut flags = 0;
            unsafe {
                matches!(GetDriveTypeW(root.as_ptr()), DRIVE_REMOVABLE | DRIVE_FIXED)
                    && GetVolumeInformationW(
                        root.as_ptr(),
                        null_mut(),
                        0,
                        null_mut(),
                        null_mut(),
                        &mut flags,
                        null_mut(),
                        0,
                    ) != 0
                    && flags & FILE_PERSISTENT_ACLS == 0
            }
        })
        .collect();
    unsafe { SetThreadErrorMode(before, null_mut()) };
    open
}

pub(super) fn is_denied(error: &LaunchError) -> bool {
    error.os_code == Some(ERROR_ACCESS_DENIED as i32)
}

struct Local(*mut c_void);

impl Drop for Local {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                LocalFree(self.0);
            }
        }
    }
}

fn win32(operation: &'static str, code: u32) -> Result<(), LaunchError> {
    if code == 0 {
        return Ok(());
    }
    let words = std::io::Error::from_raw_os_error(code as i32).to_string();
    Err(LaunchError::os(operation, code as i32, words))
}

fn checked(operation: &'static str, result: i32) -> Result<(), LaunchError> {
    if result >= 0 {
        return Ok(());
    }
    let words = std::io::Error::from_raw_os_error(result).to_string();
    Err(LaunchError::os(operation, result, words))
}
