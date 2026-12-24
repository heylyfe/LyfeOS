//! AppContainer identity for the worker. Nothing here needs administrator rights.

use super::{last_error, windows_error, OwnedHandle};
use crate::PreviewError;
use std::fs::OpenOptions;
use std::mem::{size_of, zeroed};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use windows_sys::core::PCWSTR;
use windows_sys::Win32::Foundation::{LocalFree, ERROR_ALREADY_EXISTS, HANDLE, PSID, WAIT_FAILED};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
    SetEntriesInAclW, SetSecurityInfo, EXPLICIT_ACCESS_W, GRANT_ACCESS, SE_FILE_OBJECT,
    TRUSTEE_IS_SID,
};
use windows_sys::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeleteAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};
use windows_sys::Win32::Security::{
    FreeSid, ACL, DACL_SECURITY_INFORMATION, SC_HANDLE, SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, READ_CONTROL, WRITE_DAC,
};
use windows_sys::Win32::System::Services::{
    CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus, SC_MANAGER_CONNECT,
    SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_STATUS,
};
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseDesktop, CreateDesktopW, DESKTOP_CREATEWINDOW, DESKTOP_READOBJECTS, DESKTOP_WRITEOBJECTS,
    HDESK,
};
use windows_sys::Win32::System::Threading::{
    CreateMutexW, ReleaseMutex, WaitForSingleObject, INFINITE,
};

const PROFILE_NAME: PCWSTR = windows_sys::w!("LyfeOS.Preview.Worker");

/// One worker at a time registers the profile, across threads and Preview windows. Windows can
/// return ERROR_KEY_DELETED when two do it at once.
struct ProfileTurn(OwnedHandle);

impl ProfileTurn {
    fn take() -> Result<Self, PreviewError> {
        let name = windows_sys::w!("Local\\LyfeOS.Preview.Profile");
        let mutex = OwnedHandle::new(unsafe { CreateMutexW(null(), 0, name) }, "CreateMutexW")?;
        // An abandoned mutex is ours too: registering again is harmless.
        if unsafe { WaitForSingleObject(mutex.raw(), INFINITE) } == WAIT_FAILED {
            return Err(last_error("WaitForSingleObject(profile)"));
        }
        Ok(Self(mutex))
    }
}

impl Drop for ProfileTurn {
    fn drop(&mut self) {
        unsafe {
            ReleaseMutex(self.0.raw());
        }
    }
}

pub(super) struct Container(PSID);

impl Drop for Container {
    fn drop(&mut self) {
        unsafe {
            FreeSid(self.0);
        }
    }
}

impl Container {
    /// CreateProcess refuses an AppContainer whose per-user profile is not registered.
    pub(super) fn open() -> Result<Self, PreviewError> {
        let _turn = ProfileTurn::take()?;
        let mut sid = null_mut();
        let created = unsafe {
            CreateAppContainerProfile(
                PROFILE_NAME,
                windows_sys::w!("Preview worker"),
                windows_sys::w!("Isolated file parser for Preview"),
                null(),
                0,
                &mut sid,
            )
        };
        if created == hresult(ERROR_ALREADY_EXISTS) {
            let derived =
                unsafe { DeriveAppContainerSidFromAppContainerName(PROFILE_NAME, &mut sid) };
            check(derived, "DeriveAppContainerSidFromAppContainerName")?;
        } else {
            check(created, "CreateAppContainerProfile")?;
        }
        Ok(Self(sid))
    }

    /// No capabilities: Windows then blocks internet, private network and loopback.
    pub(super) fn capabilities(&self) -> SECURITY_CAPABILITIES {
        SECURITY_CAPABILITIES {
            AppContainerSid: self.0,
            Capabilities: null_mut(),
            CapabilityCount: 0,
            Reserved: 0,
        }
    }

    /// Lets this container, and no other, read and run the worker program file.
    pub(super) fn allow_worker(&self, worker_path: &Path) -> Result<(), PreviewError> {
        let file = OpenOptions::new()
            .access_mode(READ_CONTROL | WRITE_DAC)
            .open(worker_path)?;
        let handle = file.as_raw_handle() as HANDLE;
        let mut current: *mut ACL = null_mut();
        let mut descriptor = LocalMemory(null_mut());
        let result = unsafe {
            GetSecurityInfo(
                handle,
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                &mut current,
                null_mut(),
                &mut descriptor.0,
            )
        };
        if result != 0 {
            return Err(windows_error("GetSecurityInfo(worker)", result));
        }
        let mut entry: EXPLICIT_ACCESS_W = unsafe { zeroed() };
        entry.grfAccessPermissions = FILE_GENERIC_READ | FILE_GENERIC_EXECUTE;
        entry.grfAccessMode = GRANT_ACCESS;
        entry.Trustee.TrusteeForm = TRUSTEE_IS_SID;
        entry.Trustee.ptstrName = self.0.cast();
        let mut updated: *mut ACL = null_mut();
        let result = unsafe { SetEntriesInAclW(1, &entry, current, &mut updated) };
        let updated = LocalMemory(updated.cast());
        if result != 0 {
            return Err(windows_error("SetEntriesInAclW(worker)", result));
        }
        let result = unsafe {
            SetSecurityInfo(
                handle,
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                updated.0.cast(),
                null(),
            )
        };
        if result != 0 {
            return Err(windows_error("SetSecurityInfo(worker)", result));
        }
        Ok(())
    }

    /// A desktop that is never shown, so the worker shares no windows or input with the user.
    pub(super) fn desktop(&self) -> Result<WorkerDesktop, PreviewError> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let mut text = null_mut();
        if unsafe { ConvertSidToStringSidW(self.0, &mut text) } == 0 {
            return Err(last_error("ConvertSidToStringSidW"));
        }
        let text_memory = LocalMemory(text.cast());
        let length = (0..)
            .take_while(|&index| unsafe { *text.add(index) } != 0)
            .count();
        let sid = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, length) });
        drop(text_memory);
        // An AppContainer needs both a normal grant and its own; it runs at low integrity.
        let sddl = wide(&format!(
            "D:(A;;GRGWGX;;;WD)(A;;GRGWGX;;;{sid})S:(ML;;NW;;;LW)"
        ));
        let mut descriptor = LocalMemory(null_mut());
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                1,
                &mut descriptor.0,
                null_mut(),
            )
        } == 0
        {
            return Err(last_error("desktop security descriptor"));
        }
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: 0,
        };
        let name = wide(&format!(
            "LyfeOS-Preview-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let handle = unsafe {
            CreateDesktopW(
                name.as_ptr(),
                null(),
                null(),
                0,
                DESKTOP_CREATEWINDOW | DESKTOP_READOBJECTS | DESKTOP_WRITEOBJECTS,
                &attributes,
            )
        };
        if handle == 0 {
            return Err(last_error("CreateDesktopW"));
        }
        Ok(WorkerDesktop { handle, name })
    }
}

pub(super) struct WorkerDesktop {
    handle: HDESK,
    name: Vec<u16>,
}

impl WorkerDesktop {
    pub(super) fn name(&mut self) -> *mut u16 {
        self.name.as_mut_ptr()
    }
}

impl Drop for WorkerDesktop {
    fn drop(&mut self) {
        unsafe {
            CloseDesktop(self.handle);
        }
    }
}

/// The firewall service installs the rules that keep AppContainers offline, so without it the
/// worker must not start. Any user may read a service's status.
pub(super) fn require_firewall_service() -> Result<(), PreviewError> {
    let manager = Service(unsafe { OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT) });
    if manager.0 == 0 {
        return Err(last_error("OpenSCManagerW"));
    }
    let service = Service(unsafe {
        OpenServiceW(manager.0, windows_sys::w!("MpsSvc"), SERVICE_QUERY_STATUS)
    });
    if service.0 == 0 {
        return Err(last_error("OpenServiceW(MpsSvc)"));
    }
    let mut status: SERVICE_STATUS = unsafe { zeroed() };
    if unsafe { QueryServiceStatus(service.0, &mut status) } == 0 {
        return Err(last_error("QueryServiceStatus(MpsSvc)"));
    }
    if status.dwCurrentState != SERVICE_RUNNING {
        return Err(PreviewError::SandboxUnavailable(
            "the Windows Firewall service is not running, so the worker cannot be kept offline"
                .to_string(),
        ));
    }
    Ok(())
}

/// Undoes `Container::open`: removes the per-user profile folder and registry entry.
pub(crate) fn remove_profile() -> Result<(), PreviewError> {
    let result = unsafe { DeleteAppContainerProfile(PROFILE_NAME) };
    check(result, "DeleteAppContainerProfile")
}

struct Service(SC_HANDLE);

impl Drop for Service {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                CloseServiceHandle(self.0);
            }
        }
    }
}

struct LocalMemory(*mut std::ffi::c_void);

impl Drop for LocalMemory {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                LocalFree(self.0);
            }
        }
    }
}

fn hresult(code: u32) -> i32 {
    (0x8007_0000 | code) as i32
}

fn check(result: i32, operation: &str) -> Result<(), PreviewError> {
    if result < 0 {
        Err(windows_error(operation, result as u32))
    } else {
        Ok(())
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}
