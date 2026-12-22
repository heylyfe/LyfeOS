use crate::PreviewError;
use std::ffi::c_void;
use std::io;
use std::mem::{size_of, size_of_val, zeroed};
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::path::Path;
use std::process::Command;
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::Win32::Foundation::{
    CloseHandle, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::{
    TokenCapabilities, TokenElevation, TokenElevationType, TokenElevationTypeFull,
    TokenIsAppContainer, TOKEN_ELEVATION, TOKEN_GROUPS, TOKEN_QUERY,
};
use windows_sys::Win32::System::JobObjects::{
    CreateJobObjectW, IsProcessInJob, JobObjectBasicUIRestrictions,
    JobObjectEndOfJobTimeInformation, JobObjectExtendedLimitInformation, QueryInformationJobObject,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_BASIC_UI_RESTRICTIONS,
    JOBOBJECT_END_OF_JOB_TIME_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
    JOB_OBJECT_LIMIT_JOB_MEMORY, JOB_OBJECT_LIMIT_JOB_TIME, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOB_OBJECT_LIMIT_PROCESS_TIME,
    JOB_OBJECT_TERMINATE_AT_END_OF_JOB, JOB_OBJECT_UILIMIT_DESKTOP,
    JOB_OBJECT_UILIMIT_DISPLAYSETTINGS, JOB_OBJECT_UILIMIT_EXITWINDOWS,
    JOB_OBJECT_UILIMIT_GLOBALATOMS, JOB_OBJECT_UILIMIT_HANDLES, JOB_OBJECT_UILIMIT_READCLIPBOARD,
    JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS, JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, OpenProcessToken, ProcessChildProcessPolicy,
    ProcessExtensionPointDisablePolicy, SetProcessMitigationPolicy, WaitForSingleObject,
};

mod container;
mod spawn;

pub(crate) use container::remove_profile;
pub(crate) use spawn::{spawn, WindowsChild};

pub(super) struct OwnedHandle(HANDLE);

impl OwnedHandle {
    pub(super) fn new(handle: HANDLE, operation: &str) -> Result<Self, PreviewError> {
        if handle == 0 || handle == INVALID_HANDLE_VALUE {
            Err(last_error(operation))
        } else {
            Ok(Self(handle))
        }
    }

    pub(super) fn raw(&self) -> HANDLE {
        self.0
    }

    pub(super) fn into_file(self) -> std::fs::File {
        use std::os::windows::io::FromRawHandle;
        let handle = self.0;
        std::mem::forget(self);
        unsafe { std::fs::File::from_raw_handle(handle as *mut c_void) }
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if self.0 != 0 && self.0 != INVALID_HANDLE_VALUE {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

pub(super) fn last_error(operation: &str) -> PreviewError {
    PreviewError::SandboxUnavailable(format!("{operation}: {}", io::Error::last_os_error()))
}

pub(super) fn windows_error(operation: &str, code: u32) -> PreviewError {
    PreviewError::SandboxUnavailable(format!("{operation}: Windows error 0x{code:08x}"))
}

pub(super) struct Job(OwnedHandle);

impl Job {
    pub(super) fn create(memory_bytes: u64, cpu_seconds: u64) -> Result<Self, PreviewError> {
        let handle = unsafe { CreateJobObjectW(null(), null()) };
        let job = Self(OwnedHandle::new(handle, "CreateJobObjectW")?);
        let memory = usize::try_from(memory_bytes).map_err(|_| {
            PreviewError::SandboxUnavailable("worker memory limit does not fit usize".to_string())
        })?;
        let ticks = cpu_ticks(cpu_seconds)?;
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
        limits.BasicLimitInformation.PerProcessUserTimeLimit = ticks;
        limits.BasicLimitInformation.PerJobUserTimeLimit = ticks;
        limits.BasicLimitInformation.LimitFlags = required_job_flags();
        limits.BasicLimitInformation.ActiveProcessLimit = 1;
        limits.ProcessMemoryLimit = memory;
        limits.JobMemoryLimit = memory;
        set_job_information(
            job.0.raw(),
            JobObjectExtendedLimitInformation,
            &limits,
            "SetInformationJobObject(extended limits)",
        )?;
        let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS {
            UIRestrictionsClass: required_ui_flags(),
        };
        set_job_information(
            job.0.raw(),
            JobObjectBasicUIRestrictions,
            &ui,
            "SetInformationJobObject(UI restrictions)",
        )?;
        let end = JOBOBJECT_END_OF_JOB_TIME_INFORMATION {
            EndOfJobTimeAction: JOB_OBJECT_TERMINATE_AT_END_OF_JOB,
        };
        set_job_information(
            job.0.raw(),
            JobObjectEndOfJobTimeInformation,
            &end,
            "SetInformationJobObject(end-of-job action)",
        )?;
        verify_job_limits(job.0.raw(), memory_bytes, cpu_seconds)?;
        Ok(job)
    }

    pub(super) fn raw(&self) -> HANDLE {
        self.0.raw()
    }

    pub(super) fn verify_assignment(&self, process: HANDLE) -> Result<(), PreviewError> {
        let mut assigned = 0;
        if unsafe { IsProcessInJob(process, self.raw(), &mut assigned) } == 0 {
            return Err(last_error("IsProcessInJob"));
        }
        if assigned == 0 {
            return Err(PreviewError::SandboxUnavailable(
                "worker was not assigned to its Job Object".to_string(),
            ));
        }
        Ok(())
    }

    pub(super) fn terminate(&self) -> Result<(), PreviewError> {
        if unsafe { TerminateJobObject(self.raw(), 1) } == 0 {
            Err(last_error("TerminateJobObject"))
        } else {
            Ok(())
        }
    }
}

pub(super) fn create_restricted_token() -> Result<OwnedHandle, PreviewError> {
    use windows_sys::Win32::Security::{
        CreateRestrictedToken, CreateWellKnownSid, WinBuiltinAdministratorsSid,
        DISABLE_MAX_PRIVILEGE, LUA_TOKEN, SID_AND_ATTRIBUTES, TOKEN_ASSIGN_PRIMARY,
        TOKEN_DUPLICATE,
    };

    let mut current = 0;
    if unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ASSIGN_PRIMARY | TOKEN_DUPLICATE | TOKEN_QUERY,
            &mut current,
        )
    } == 0
    {
        return Err(last_error("OpenProcessToken"));
    }
    let current = OwnedHandle::new(current, "OpenProcessToken")?;
    let mut administrator_sid = [0_u32; 32];
    let mut administrator_sid_bytes = size_of_val(&administrator_sid) as u32;
    if unsafe {
        CreateWellKnownSid(
            WinBuiltinAdministratorsSid,
            null_mut(),
            administrator_sid.as_mut_ptr().cast(),
            &mut administrator_sid_bytes,
        )
    } == 0
    {
        return Err(last_error("CreateWellKnownSid(Administrators)"));
    }
    let disable = SID_AND_ATTRIBUTES {
        Sid: administrator_sid.as_mut_ptr().cast(),
        Attributes: 0,
    };
    let mut restricted = 0;
    if unsafe {
        CreateRestrictedToken(
            current.raw(),
            DISABLE_MAX_PRIVILEGE | LUA_TOKEN,
            1,
            &disable,
            0,
            null(),
            0,
            null(),
            &mut restricted,
        )
    } == 0
    {
        return Err(last_error("CreateRestrictedToken"));
    }
    OwnedHandle::new(restricted, "CreateRestrictedToken")
}

pub(crate) fn initialize_worker(
    memory_bytes: u64,
    cpu_seconds: u64,
    svg_fonts: bool,
) -> Result<(), PreviewError> {
    verify_current_job(memory_bytes, cpu_seconds)?;
    verify_token()?;
    if svg_fonts {
        crate::image_preview::initialize_svg_fonts();
    }
    set_mitigation(ProcessChildProcessPolicy, 1)?;
    set_mitigation(ProcessExtensionPointDisablePolicy, 1)
}

pub(crate) fn self_test(
    memory_bytes: u64,
    cpu_seconds: u64,
    network_target: Option<SocketAddr>,
) -> Result<(), PreviewError> {
    verify_current_job(memory_bytes, cpu_seconds)?;
    verify_token()?;
    if let Ok(mut child) = Command::new("cmd.exe").args(["/C", "exit 0"]).spawn() {
        let _ = child.kill();
        let _ = child.wait();
        return Err(PreviewError::SandboxUnavailable(
            "child process creation succeeded after lockdown".to_string(),
        ));
    }
    if let Some(target) = network_target {
        if TcpStream::connect_timeout(&target, Duration::from_millis(250)).is_ok() {
            return Err(PreviewError::SandboxUnavailable(
                "loopback TCP connection succeeded after lockdown".to_string(),
            ));
        }
    } else if let Ok(socket) = UdpSocket::bind("127.0.0.1:0") {
        if socket.send_to(&[0], "127.0.0.1:9").is_ok() {
            return Err(PreviewError::SandboxUnavailable(
                "UDP send succeeded after lockdown".to_string(),
            ));
        }
    }
    Ok(())
}

fn verify_current_job(memory_bytes: u64, cpu_seconds: u64) -> Result<(), PreviewError> {
    let mut assigned = 0;
    if unsafe { IsProcessInJob(GetCurrentProcess(), 0, &mut assigned) } == 0 {
        return Err(last_error("IsProcessInJob(current)"));
    }
    if assigned == 0 {
        return Err(PreviewError::SandboxUnavailable(
            "worker is not inside a Job Object".to_string(),
        ));
    }
    verify_job_limits(0, memory_bytes, cpu_seconds)
}

fn verify_token() -> Result<(), PreviewError> {
    let mut token = 0;
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(last_error("OpenProcessToken(verify)"));
    }
    let token = OwnedHandle::new(token, "OpenProcessToken(verify)")?;
    let mut elevation: TOKEN_ELEVATION = unsafe { zeroed() };
    get_token_information(token.raw(), TokenElevation, &mut elevation)?;
    if elevation.TokenIsElevated != 0 {
        return Err(PreviewError::SandboxUnavailable(
            "worker token is elevated".to_string(),
        ));
    }
    let mut elevation_type = 0_u32;
    get_token_information(token.raw(), TokenElevationType, &mut elevation_type)?;
    if elevation_type == TokenElevationTypeFull as u32 {
        return Err(PreviewError::SandboxUnavailable(
            "worker token has full elevation type".to_string(),
        ));
    }
    let mut app_container = 0_u32;
    get_token_information(token.raw(), TokenIsAppContainer, &mut app_container)?;
    if app_container == 0 {
        return Err(PreviewError::SandboxUnavailable(
            "worker is not inside an AppContainer".to_string(),
        ));
    }
    let mut capabilities: TOKEN_GROUPS = unsafe { zeroed() };
    get_token_information(token.raw(), TokenCapabilities, &mut capabilities)?;
    if capabilities.GroupCount != 0 {
        return Err(PreviewError::SandboxUnavailable(
            "worker AppContainer has capabilities".to_string(),
        ));
    }
    Ok(())
}

fn get_token_information<T>(
    token: HANDLE,
    class: windows_sys::Win32::Security::TOKEN_INFORMATION_CLASS,
    value: &mut T,
) -> Result<(), PreviewError> {
    let mut required = 0;
    if unsafe {
        windows_sys::Win32::Security::GetTokenInformation(
            token,
            class,
            (value as *mut T).cast(),
            size_of_val(value) as u32,
            &mut required,
        )
    } == 0
    {
        Err(last_error("GetTokenInformation"))
    } else {
        Ok(())
    }
}

fn set_mitigation(
    policy: windows_sys::Win32::System::Threading::PROCESS_MITIGATION_POLICY,
    flags: u32,
) -> Result<(), PreviewError> {
    if unsafe {
        SetProcessMitigationPolicy(policy, (&flags as *const u32).cast(), size_of::<u32>())
    } == 0
    {
        Err(last_error("SetProcessMitigationPolicy"))
    } else {
        Ok(())
    }
}

fn verify_job_limits(job: HANDLE, memory_bytes: u64, cpu_seconds: u64) -> Result<(), PreviewError> {
    let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
    query_job_information(job, JobObjectExtendedLimitInformation, &mut limits)?;
    let memory = usize::try_from(memory_bytes).map_err(|_| {
        PreviewError::SandboxUnavailable("worker memory limit does not fit usize".to_string())
    })?;
    let ticks = cpu_ticks(cpu_seconds)?;
    if limits.BasicLimitInformation.LimitFlags & required_job_flags() != required_job_flags()
        || limits.BasicLimitInformation.ActiveProcessLimit != 1
        || limits.BasicLimitInformation.PerProcessUserTimeLimit != ticks
        || limits.BasicLimitInformation.PerJobUserTimeLimit != ticks
        || limits.ProcessMemoryLimit != memory
        || limits.JobMemoryLimit != memory
    {
        return Err(PreviewError::SandboxUnavailable(
            "Job Object limits do not match the requested budgets".to_string(),
        ));
    }
    let mut ui: JOBOBJECT_BASIC_UI_RESTRICTIONS = unsafe { zeroed() };
    query_job_information(job, JobObjectBasicUIRestrictions, &mut ui)?;
    if ui.UIRestrictionsClass & required_ui_flags() != required_ui_flags() {
        return Err(PreviewError::SandboxUnavailable(
            "Job Object UI restrictions are incomplete".to_string(),
        ));
    }
    Ok(())
}

fn set_job_information<T>(
    job: HANDLE,
    class: windows_sys::Win32::System::JobObjects::JOBOBJECTINFOCLASS,
    value: &T,
    operation: &str,
) -> Result<(), PreviewError> {
    if unsafe {
        SetInformationJobObject(
            job,
            class,
            (value as *const T).cast(),
            size_of_val(value) as u32,
        )
    } == 0
    {
        Err(last_error(operation))
    } else {
        Ok(())
    }
}

fn query_job_information<T>(
    job: HANDLE,
    class: windows_sys::Win32::System::JobObjects::JOBOBJECTINFOCLASS,
    value: &mut T,
) -> Result<(), PreviewError> {
    if unsafe {
        QueryInformationJobObject(
            job,
            class,
            (value as *mut T).cast(),
            size_of_val(value) as u32,
            null_mut(),
        )
    } == 0
    {
        Err(last_error("QueryInformationJobObject"))
    } else {
        Ok(())
    }
}

fn required_job_flags() -> u32 {
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION
        | JOB_OBJECT_LIMIT_JOB_MEMORY
        | JOB_OBJECT_LIMIT_PROCESS_MEMORY
        | JOB_OBJECT_LIMIT_JOB_TIME
        | JOB_OBJECT_LIMIT_PROCESS_TIME
        | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
}

fn required_ui_flags() -> u32 {
    JOB_OBJECT_UILIMIT_HANDLES
        | JOB_OBJECT_UILIMIT_READCLIPBOARD
        | JOB_OBJECT_UILIMIT_WRITECLIPBOARD
        | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
        | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
        | JOB_OBJECT_UILIMIT_GLOBALATOMS
        | JOB_OBJECT_UILIMIT_DESKTOP
        | JOB_OBJECT_UILIMIT_EXITWINDOWS
}

fn cpu_ticks(cpu_seconds: u64) -> Result<i64, PreviewError> {
    let ticks = cpu_seconds.saturating_mul(10_000_000);
    i64::try_from(ticks)
        .map_err(|_| PreviewError::SandboxUnavailable("worker CPU limit is too large".to_string()))
}

pub(super) fn exit_status(process: HANDLE, wait: u32) -> Result<Option<u32>, PreviewError> {
    let result = unsafe { WaitForSingleObject(process, wait) };
    if result == WAIT_TIMEOUT {
        return Ok(None);
    }
    if result != WAIT_OBJECT_0 {
        return Err(last_error("WaitForSingleObject"));
    }
    let mut code = 0;
    if unsafe { GetExitCodeProcess(process, &mut code) } == 0 {
        return Err(last_error("GetExitCodeProcess"));
    }
    Ok(Some(code))
}

pub(super) fn canonical_worker(path: &Path) -> Result<std::path::PathBuf, PreviewError> {
    std::fs::canonicalize(path).map_err(|error| {
        PreviewError::SandboxUnavailable(format!("cannot resolve worker path: {error}"))
    })
}
