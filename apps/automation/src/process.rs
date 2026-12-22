use crate::protocol::{read_response, write_request, WorkerRequest, WorkerResponse};
use crate::{Action, ActionError, ActionOutput, ActionWorker, CancellationToken, WorkerLauncher};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

const POLL_INTERVAL: Duration = Duration::from_millis(10);

#[derive(Clone, Debug)]
pub struct ProcessWorkerLauncher {
    executable: PathBuf,
    args: Vec<OsString>,
    environment: BTreeMap<OsString, OsString>,
}

impl ProcessWorkerLauncher {
    pub fn new(executable: impl Into<PathBuf>) -> Self {
        Self {
            executable: executable.into(),
            args: Vec::new(),
            environment: BTreeMap::new(),
        }
    }

    pub fn with_arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub fn with_env(mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.environment.insert(key.into(), value.into());
        self
    }

    pub fn executable(&self) -> &Path {
        &self.executable
    }
}

impl WorkerLauncher for ProcessWorkerLauncher {
    fn launch(
        &self,
        action: Action,
        cancellation: &CancellationToken,
    ) -> Result<Box<dyn ActionWorker>, ActionError> {
        cancellation.check()?;
        let mut command = Command::new(&self.executable);
        command
            .args(&self.args)
            .envs(&self.environment)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        // The worker is a console program; without this a window would flash up.
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().map_err(|error| {
            ActionError::new(format!(
                "Could not start worker {}: {error}",
                self.executable.display()
            ))
        })?;
        let platform = match PlatformProcess::attach(&child) {
            Ok(platform) => platform,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        };
        let stdout = match child.stdout.take() {
            Some(stdout) => stdout,
            None => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ActionError::new("Worker stdout was not captured"));
            }
        };
        let (sender, receiver) = mpsc::channel();
        if let Err(error) = thread::Builder::new()
            .name("automation-worker-response".to_owned())
            .spawn(move || {
                let _ = sender.send(read_response(stdout));
            })
        {
            let _ = child.kill();
            let _ = child.wait();
            return Err(ActionError::new(format!(
                "Could not start worker response reader: {error}"
            )));
        }
        let mut worker = ProcessWorker {
            child,
            response: receiver,
            platform,
            finished: false,
        };
        if let Err(error) = worker.send_request(&WorkerRequest::new(action)) {
            let _ = worker.terminate();
            return Err(error);
        }
        if cancellation.is_cancelled() {
            let _ = worker.terminate();
            return Err(ActionError::new("Worker cancelled during startup"));
        }
        Ok(Box::new(worker))
    }
}

struct ProcessWorker {
    child: Child,
    response: mpsc::Receiver<Result<WorkerResponse, ActionError>>,
    platform: PlatformProcess,
    finished: bool,
}

impl ProcessWorker {
    fn send_request(&mut self, request: &WorkerRequest) -> Result<(), ActionError> {
        let mut stdin = self
            .child
            .stdin
            .take()
            .ok_or_else(|| ActionError::new("Worker stdin was not captured"))?;
        write_request(&mut stdin, request)
    }

    fn terminate(&mut self) -> Result<(), ActionError> {
        let terminate_result = self.platform.terminate();
        let wait_result = self.child.wait().map_err(ActionError::from);
        if terminate_result.is_ok() && wait_result.is_ok() {
            self.finished = true;
        }
        terminate_result?;
        wait_result?;
        Ok(())
    }

    fn complete(
        &mut self,
        status: ExitStatus,
        response: Result<WorkerResponse, ActionError>,
    ) -> Result<ActionOutput, ActionError> {
        let response = match response {
            Ok(response) => response,
            Err(error) => {
                if self.platform.terminate().is_ok() {
                    self.finished = true;
                }
                return Err(error);
            }
        };
        if !status.success() {
            if self.platform.terminate().is_ok() {
                self.finished = true;
            }
            return Err(ActionError::new(format!("Worker exited with {status}")));
        }
        match response {
            WorkerResponse::Succeeded(output) => {
                self.platform.release_success()?;
                self.finished = true;
                Ok(output)
            }
            WorkerResponse::Failed(message) => {
                if self.platform.terminate().is_ok() {
                    self.finished = true;
                }
                Err(ActionError::new(message))
            }
        }
    }
}

impl ActionWorker for ProcessWorker {
    fn wait(&mut self, cancellation: &CancellationToken) -> Result<ActionOutput, ActionError> {
        let mut response = None;
        let mut status = None;
        loop {
            if cancellation.is_cancelled() {
                self.terminate()?;
                return Err(ActionError::new("Worker killed after cancellation"));
            }
            if response.is_none() {
                match self.response.recv_timeout(POLL_INTERVAL) {
                    Ok(Ok(result)) => response = Some(Ok(result)),
                    Ok(Err(error)) => {
                        let _ = self.terminate();
                        return Err(error);
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => {
                        return Err(ActionError::new("Worker response channel closed"));
                    }
                }
            }
            if status.is_none() {
                status = self.child.try_wait()?;
            }
            if response.is_some() && status.is_some() {
                if let (Some(status), Some(response)) = (status.take(), response.take()) {
                    return self.complete(status, response);
                }
            }
        }
    }
}

impl Drop for ProcessWorker {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self.terminate();
        }
    }
}

#[cfg(target_os = "linux")]
struct PlatformProcess {
    process_group: i32,
}

#[cfg(target_os = "linux")]
impl PlatformProcess {
    fn attach(child: &Child) -> Result<Self, ActionError> {
        Ok(Self {
            process_group: child.id() as i32,
        })
    }

    fn terminate(&self) -> Result<(), ActionError> {
        let result = unsafe { libc::kill(-self.process_group, libc::SIGKILL) };
        if result == 0 {
            return Ok(());
        }
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::ESRCH) {
            Ok(())
        } else {
            Err(ActionError::new(format!(
                "Could not kill worker process group: {error}"
            )))
        }
    }

    fn release_success(&mut self) -> Result<(), ActionError> {
        Ok(())
    }
}

#[cfg(windows)]
struct PlatformProcess {
    job: isize,
    process: isize,
}

#[cfg(windows)]
impl PlatformProcess {
    fn attach(child: &Child) -> Result<Self, ActionError> {
        use std::ffi::c_void;
        use std::mem::{size_of, zeroed};
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
        };

        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(windows_error("CreateJobObjectW failed"));
            }
            let mut information: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
            information.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &information as *const _ as *const c_void,
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ) == 0
            {
                CloseHandle(job);
                return Err(windows_error("SetInformationJobObject failed"));
            }
            let process = OpenProcess(
                PROCESS_SET_QUOTA | PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
                0,
                child.id(),
            );
            if process.is_null() {
                CloseHandle(job);
                return Err(windows_error("OpenProcess failed"));
            }
            if AssignProcessToJobObject(job, process) == 0 {
                CloseHandle(process);
                CloseHandle(job);
                return Err(windows_error("AssignProcessToJobObject failed"));
            }
            Ok(Self {
                job: job as isize,
                process: process as isize,
            })
        }
    }

    fn terminate(&self) -> Result<(), ActionError> {
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::System::JobObjects::TerminateJobObject;
        let result = unsafe { TerminateJobObject(self.job as HANDLE, 1) };
        if result == 0 {
            Err(windows_error("TerminateJobObject failed"))
        } else {
            Ok(())
        }
    }

    fn release_success(&mut self) -> Result<(), ActionError> {
        use std::ffi::c_void;
        use std::mem::{size_of, zeroed};
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::System::JobObjects::{
            JobObjectExtendedLimitInformation, SetInformationJobObject,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        };
        unsafe {
            let information: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
            if SetInformationJobObject(
                self.job as HANDLE,
                JobObjectExtendedLimitInformation,
                &information as *const _ as *const c_void,
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ) == 0
            {
                return Err(windows_error("Could not release the completed worker job"));
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
impl Drop for PlatformProcess {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        unsafe {
            CloseHandle(self.process as HANDLE);
            CloseHandle(self.job as HANDLE);
        }
    }
}

#[cfg(windows)]
fn windows_error(context: &str) -> ActionError {
    ActionError::new(format!("{context}: {}", std::io::Error::last_os_error()))
}

#[cfg(not(any(windows, target_os = "linux")))]
struct PlatformProcess;

#[cfg(not(any(windows, target_os = "linux")))]
impl PlatformProcess {
    fn attach(_child: &Child) -> Result<Self, ActionError> {
        Err(ActionError::new(
            "Isolated workers are supported only on Windows and Linux",
        ))
    }

    fn terminate(&self) -> Result<(), ActionError> {
        Ok(())
    }

    fn release_success(&mut self) -> Result<(), ActionError> {
        Ok(())
    }
}
