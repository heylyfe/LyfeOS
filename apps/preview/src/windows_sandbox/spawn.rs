use super::network::NetworkBlock;
use super::{canonical_worker, create_restricted_token, exit_status, last_error, Job, OwnedHandle};
use crate::PreviewError;
use std::ffi::{c_void, OsStr, OsString};
use std::fs::File;
use std::mem::{size_of, size_of_val, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::ExitStatusExt;
use std::path::Path;
use std::process::ExitStatus;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    SetHandleInformation, GENERIC_READ, GENERIC_WRITE, HANDLE, HANDLE_FLAG_INHERIT,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateProcessAsUserW, DeleteProcThreadAttributeList, InitializeProcThreadAttributeList,
    ResumeThread, UpdateProcThreadAttribute, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT,
    EXTENDED_STARTUPINFO_PRESENT, LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION,
    PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
    PROC_THREAD_ATTRIBUTE_JOB_LIST, STARTUPINFOEXW,
};

const STARTF_USESHOWWINDOW: u32 = 0x0000_0001;
const STARTF_USE_STD_HANDLES: u32 = 0x0000_0100;
const PROCESS_CREATION_CHILD_PROCESS_RESTRICTED: u32 = 1;

pub(crate) struct WindowsSpawn {
    pub(crate) child: WindowsChild,
    pub(crate) stdin: File,
    pub(crate) stdout: File,
}

pub(crate) struct WindowsChild {
    process: OwnedHandle,
    job: Job,
    _network: NetworkBlock,
    exit_code: Option<u32>,
}

impl WindowsChild {
    pub(crate) fn try_wait(&mut self) -> Result<Option<ExitStatus>, PreviewError> {
        if let Some(code) = self.exit_code {
            return Ok(Some(ExitStatus::from_raw(code)));
        }
        let code = exit_status(self.process.raw(), 0)?;
        if let Some(code) = code {
            self.exit_code = Some(code);
            Ok(Some(ExitStatus::from_raw(code)))
        } else {
            Ok(None)
        }
    }

    pub(crate) fn kill(&mut self) -> Result<(), PreviewError> {
        self.job.terminate()
    }

    pub(crate) fn wait(&mut self) -> Result<ExitStatus, PreviewError> {
        if let Some(code) = self.exit_code {
            return Ok(ExitStatus::from_raw(code));
        }
        let code = exit_status(self.process.raw(), u32::MAX)?.ok_or_else(|| {
            PreviewError::WorkerProtocol("infinite wait returned timeout".to_string())
        })?;
        self.exit_code = Some(code);
        Ok(ExitStatus::from_raw(code))
    }
}

impl Drop for WindowsChild {
    fn drop(&mut self) {
        if self.exit_code.is_none() {
            let _ = self.job.terminate();
        }
    }
}

pub(crate) fn spawn(
    worker_path: &Path,
    arguments: &[String],
    memory_bytes: u64,
    cpu_seconds: u64,
) -> Result<WindowsSpawn, PreviewError> {
    let worker_path = canonical_worker(worker_path)?;
    let network = NetworkBlock::new(&worker_path)?;
    let job = Job::create(memory_bytes, cpu_seconds)?;
    let token = create_restricted_token()?;
    let (stdin_read, stdin_write) = create_pipe()?;
    let (stdout_read, stdout_write) = create_pipe()?;
    let nul = open_nul()?;
    for handle in [stdin_read.raw(), stdout_write.raw(), nul.raw()] {
        set_inheritable(handle, true)?;
    }
    for handle in [stdin_write.raw(), stdout_read.raw()] {
        set_inheritable(handle, false)?;
    }

    let handles = [stdin_read.raw(), stdout_write.raw(), nul.raw()];
    let job_handles = [job.raw()];
    let child_policy = PROCESS_CREATION_CHILD_PROCESS_RESTRICTED;
    let mut attributes = AttributeList::new(3)?;
    attributes.update(
        PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
        handles.as_ptr().cast(),
        size_of_val(&handles),
    )?;
    attributes.update(
        PROC_THREAD_ATTRIBUTE_JOB_LIST as usize,
        job_handles.as_ptr().cast(),
        size_of_val(&job_handles),
    )?;
    attributes.update(
        PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY as usize,
        (&child_policy as *const u32).cast(),
        size_of::<u32>(),
    )?;

    let mut startup: STARTUPINFOEXW = unsafe { zeroed() };
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    startup.StartupInfo.lpDesktop = windows_sys::w!("").cast_mut();
    startup.StartupInfo.dwFlags = STARTF_USESHOWWINDOW | STARTF_USE_STD_HANDLES;
    startup.StartupInfo.wShowWindow = 0;
    startup.StartupInfo.hStdInput = stdin_read.raw();
    startup.StartupInfo.hStdOutput = stdout_write.raw();
    startup.StartupInfo.hStdError = nul.raw();
    startup.lpAttributeList = attributes.as_mut_ptr();
    let application = wide_null(worker_path.as_os_str());
    let mut command_line = command_line(&worker_path, arguments);
    let current_directory = worker_path
        .parent()
        .map(|path| wide_null(path.as_os_str()))
        .unwrap_or_else(|| wide_null(OsStr::new("C:\\Windows")));
    let environment = environment_block();
    let mut information: PROCESS_INFORMATION = unsafe { zeroed() };
    let created = unsafe {
        CreateProcessAsUserW(
            token.raw(),
            application.as_ptr(),
            command_line.as_mut_ptr(),
            null(),
            null(),
            1,
            CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
            environment.as_ptr().cast(),
            current_directory.as_ptr(),
            &startup.StartupInfo,
            &mut information,
        )
    };
    if created == 0 {
        return Err(last_error("CreateProcessAsUserW"));
    }
    let process = OwnedHandle::new(information.hProcess, "CreateProcessAsUserW(process)")?;
    let thread = OwnedHandle::new(information.hThread, "CreateProcessAsUserW(thread)")?;
    let child = WindowsChild {
        process,
        job,
        _network: network,
        exit_code: None,
    };
    child.job.verify_assignment(child.process.raw())?;
    let previous = unsafe { ResumeThread(thread.raw()) };
    if previous == u32::MAX {
        return Err(last_error("ResumeThread"));
    }
    if previous != 1 {
        return Err(PreviewError::SandboxUnavailable(
            "worker thread had an unexpected suspend count".to_string(),
        ));
    }
    let stdin = stdin_write.into_file();
    let stdout = stdout_read.into_file();
    Ok(WindowsSpawn {
        child,
        stdin,
        stdout,
    })
}

struct AttributeList {
    buffer: Vec<usize>,
    initialized: bool,
}

impl AttributeList {
    fn new(count: u32) -> Result<Self, PreviewError> {
        let mut size = 0;
        unsafe {
            InitializeProcThreadAttributeList(null_mut(), count, 0, &mut size);
        }
        if size == 0 {
            return Err(last_error("InitializeProcThreadAttributeList(size)"));
        }
        let words = size.saturating_add(size_of::<usize>() - 1) / size_of::<usize>();
        let mut buffer = vec![0_usize; words];
        if unsafe {
            InitializeProcThreadAttributeList(buffer.as_mut_ptr().cast(), count, 0, &mut size)
        } == 0
        {
            return Err(last_error("InitializeProcThreadAttributeList"));
        }
        Ok(Self {
            buffer,
            initialized: true,
        })
    }

    fn as_mut_ptr(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        self.buffer.as_mut_ptr().cast()
    }

    fn update(
        &mut self,
        attribute: usize,
        value: *const c_void,
        size: usize,
    ) -> Result<(), PreviewError> {
        if unsafe {
            UpdateProcThreadAttribute(
                self.as_mut_ptr(),
                0,
                attribute,
                value,
                size,
                null_mut(),
                null(),
            )
        } == 0
        {
            Err(last_error("UpdateProcThreadAttribute"))
        } else {
            Ok(())
        }
    }
}

impl Drop for AttributeList {
    fn drop(&mut self) {
        if self.initialized {
            unsafe {
                DeleteProcThreadAttributeList(self.as_mut_ptr());
            }
        }
    }
}

fn create_pipe() -> Result<(OwnedHandle, OwnedHandle), PreviewError> {
    let mut read = 0;
    let mut write = 0;
    if unsafe { CreatePipe(&mut read, &mut write, null(), 0) } == 0 {
        return Err(last_error("CreatePipe"));
    }
    let read = OwnedHandle::new(read, "CreatePipe(read)")?;
    let write = OwnedHandle::new(write, "CreatePipe(write)")?;
    Ok((read, write))
}

fn open_nul() -> Result<OwnedHandle, PreviewError> {
    let handle = unsafe {
        CreateFileW(
            windows_sys::w!("NUL"),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            0,
        )
    };
    OwnedHandle::new(handle, "CreateFileW(NUL)")
}

fn set_inheritable(handle: HANDLE, inheritable: bool) -> Result<(), PreviewError> {
    let flags = if inheritable { HANDLE_FLAG_INHERIT } else { 0 };
    if unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, flags) } == 0 {
        Err(last_error("SetHandleInformation"))
    } else {
        Ok(())
    }
}

fn command_line(worker_path: &Path, arguments: &[String]) -> Vec<u16> {
    let mut line = Vec::new();
    push_argument(&mut line, worker_path.as_os_str());
    for argument in arguments {
        line.push(b' ' as u16);
        push_argument(&mut line, OsStr::new(argument));
    }
    line.push(0);
    line
}

fn push_argument(line: &mut Vec<u16>, argument: &OsStr) {
    let wide = argument.encode_wide().collect::<Vec<_>>();
    let quotes = wide.is_empty()
        || wide
            .iter()
            .any(|unit| matches!(*unit, 0x20 | 0x09 | 0x0a | 0x0d | 0x22));
    if !quotes {
        line.extend_from_slice(&wide);
        return;
    }
    line.push(b'"' as u16);
    let mut backslashes = 0_usize;
    for unit in wide {
        if unit == b'\\' as u16 {
            backslashes += 1;
            continue;
        }
        if unit == b'"' as u16 {
            line.extend(std::iter::repeat_n(b'\\' as u16, backslashes * 2 + 1));
            line.push(unit);
        } else {
            line.extend(std::iter::repeat_n(b'\\' as u16, backslashes));
            line.push(unit);
        }
        backslashes = 0;
    }
    line.extend(std::iter::repeat_n(b'\\' as u16, backslashes * 2));
    line.push(b'"' as u16);
}

fn environment_block() -> Vec<u16> {
    let mut system_root = OsString::from("SYSTEMROOT=");
    system_root
        .push(std::env::var_os("SYSTEMROOT").unwrap_or_else(|| OsString::from("C:\\Windows")));
    system_root
        .encode_wide()
        .chain(Some(0))
        .chain(Some(0))
        .collect()
}

fn wide_null(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(Some(0)).collect()
}
