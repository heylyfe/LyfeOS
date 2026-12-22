//! Windows backend, first slice: Job Objects for the current user.
//!
//! What this does for real: one Job Object per session with a hard CPU cap,
//! a committed-memory limit, an active-process limit, below-normal priority,
//! every UI restriction from the plan, kill-on-close and no breakaway;
//! processes are created suspended with no window, assigned to the job, then
//! resumed; the emergency stop is `TerminateJobObject`.
//!
//! What it does NOT do yet (needs the broker service and an owner-approved,
//! reversible setup step): run as a separate account, use a separate window
//! station, apply firewall rules or ACL grants, lower the integrity level,
//! apply the network rate cap, or sweep processes outside the job. Those parts
//! of the `LaunchPlan` are ignored here, and `JobLauncher::ignored_plan_parts`
//! lists them so nobody mistakes this backend for the full sandbox.
//!
//! With `LaunchPlan::contain_files` programs also start in an AppContainer
//! that can open only the plan's folders (`container.rs`). That uses the
//! plan's ACL grants; nothing else does.
//!
//! No administrator rights are needed and nothing system-wide is changed.
//! `JobLauncher::admin` allows asking for them where a folder needs it.

mod admin;
pub mod check;
mod container;

pub use admin::{run as run_admin, ARGUMENT as ADMIN_ARGUMENT};
pub use container::unprotected_drives;

use self::admin::AdminHelp;
use self::container::{is_contained, is_denied, places, Container, Held, StartList};
use crate::launcher::{LaunchError, LaunchRequest, SandboxLauncher, TeardownReport};
use crate::plan::{JobPlan, LaunchPlan};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicAccountingInformation,
    JobObjectBasicProcessIdList, JobObjectBasicUIRestrictions, JobObjectCpuRateControlInformation,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
    TerminateJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_BASIC_UI_RESTRICTIONS,
    JOBOBJECT_CPU_RATE_CONTROL_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_CPU_RATE_CONTROL_ENABLE, JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP,
    JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
    JOB_OBJECT_LIMIT_JOB_MEMORY, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOB_OBJECT_LIMIT_PRIORITY_CLASS,
};
use windows_sys::Win32::System::Threading::{
    CreateProcessW, ResumeThread, TerminateProcess, BELOW_NORMAL_PRIORITY_CLASS,
    CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT,
    EXTENDED_STARTUPINFO_PRESENT, PROCESS_INFORMATION, STARTUPINFOEXW, STARTUPINFOW,
};

struct Job(HANDLE);

impl Drop for Job {
    fn drop(&mut self) {
        // Kill-on-close: closing the last handle ends every process in the job.
        unsafe {
            CloseHandle(self.0);
        }
    }
}

/// What one session has to put back at the end.
struct Session {
    job: Job,
    container: Option<Container>,
    /// The plan's folders, and whether the program may change them.
    folders: Vec<(PathBuf, bool)>,
    /// Where the container was let in.
    given: Vec<PathBuf>,
    help: Vec<AdminHelp>,
}

/// Job Object launcher for the current user. See the module docs for limits.
#[derive(Default)]
pub struct JobLauncher {
    jobs: BTreeMap<String, Session>,
    /// Ask for administrator rights, with the Windows question, when a folder
    /// needs them.
    pub admin: bool,
}

impl JobLauncher {
    pub fn new() -> Self {
        Self::default()
    }

    /// Plan parts this backend does not apply yet.
    pub fn ignored_plan_parts() -> &'static [&'static str] {
        &[
            "separate account (token.account)",
            "integrity level (token.integrity)",
            "restricted token (token.disable_max_privilege)",
            "non-interactive window station (station)",
            "firewall rules (firewall)",
            "ACL grants (acl), without contain_files",
            "network rate cap (job.net_bytes_per_sec)",
            "GPU preference (gpu)",
            "sweep of processes outside the job",
        ]
    }

    /// Total CPU time (user + kernel, 100 ns units) and active process count.
    pub fn accounting(&self, session: &str) -> Result<(u64, u32), LaunchError> {
        let job = self.job(session, "accounting")?;
        unsafe {
            let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = zeroed();
            if QueryInformationJobObject(
                job,
                JobObjectBasicAccountingInformation,
                &mut info as *mut _ as *mut c_void,
                size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                null_mut(),
            ) == 0
            {
                return Err(last_error("QueryInformationJobObject(accounting)"));
            }
            Ok((
                (info.TotalUserTime + info.TotalKernelTime) as u64,
                info.ActiveProcesses,
            ))
        }
    }

    /// Read back the limits actually set on the job (for verification).
    pub fn applied_limits(&self, session: &str) -> Result<AppliedLimits, LaunchError> {
        let job = self.job(session, "applied_limits")?;
        unsafe {
            let mut ext: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
            if QueryInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &mut ext as *mut _ as *mut c_void,
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                null_mut(),
            ) == 0
            {
                return Err(last_error("QueryInformationJobObject(limits)"));
            }
            let mut cpu: JOBOBJECT_CPU_RATE_CONTROL_INFORMATION = zeroed();
            if QueryInformationJobObject(
                job,
                JobObjectCpuRateControlInformation,
                &mut cpu as *mut _ as *mut c_void,
                size_of::<JOBOBJECT_CPU_RATE_CONTROL_INFORMATION>() as u32,
                null_mut(),
            ) == 0
            {
                return Err(last_error("QueryInformationJobObject(cpu)"));
            }
            let mut ui: JOBOBJECT_BASIC_UI_RESTRICTIONS = zeroed();
            if QueryInformationJobObject(
                job,
                JobObjectBasicUIRestrictions,
                &mut ui as *mut _ as *mut c_void,
                size_of::<JOBOBJECT_BASIC_UI_RESTRICTIONS>() as u32,
                null_mut(),
            ) == 0
            {
                return Err(last_error("QueryInformationJobObject(ui)"));
            }
            Ok(AppliedLimits {
                limit_flags: ext.BasicLimitInformation.LimitFlags,
                active_process_limit: ext.BasicLimitInformation.ActiveProcessLimit,
                job_memory_bytes: ext.JobMemoryLimit as u64,
                cpu_control_flags: cpu.ControlFlags,
                cpu_rate: cpu.Anonymous.CpuRate,
                ui_restrictions: ui.UIRestrictionsClass,
            })
        }
    }

    fn job(&self, session: &str, op: &'static str) -> Result<HANDLE, LaunchError> {
        self.jobs
            .get(session)
            .map(|session| session.job.0)
            .ok_or_else(|| LaunchError::new(op, format!("no session {session}")))
    }
}

/// Limits read back from Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppliedLimits {
    pub limit_flags: u32,
    pub active_process_limit: u32,
    pub job_memory_bytes: u64,
    pub cpu_control_flags: u32,
    pub cpu_rate: u32,
    pub ui_restrictions: u32,
}

fn last_error(op: &'static str) -> LaunchError {
    let code = unsafe { GetLastError() } as i32;
    LaunchError::os(
        op,
        code,
        std::io::Error::from_raw_os_error(code).to_string(),
    )
}

fn apply_limits(job: HANDLE, plan: &JobPlan) -> Result<(), LaunchError> {
    unsafe {
        let mut ext: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
        let mut flags = JOB_OBJECT_LIMIT_ACTIVE_PROCESS | JOB_OBJECT_LIMIT_JOB_MEMORY;
        if plan.kill_on_job_close {
            flags |= JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        }
        if plan.die_on_unhandled_exception {
            flags |= JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        }
        if plan.below_normal_priority {
            flags |= JOB_OBJECT_LIMIT_PRIORITY_CLASS;
            ext.BasicLimitInformation.PriorityClass = BELOW_NORMAL_PRIORITY_CLASS;
        }
        // Breakaway flags are never set, so children cannot leave the job.
        ext.BasicLimitInformation.LimitFlags = flags;
        ext.BasicLimitInformation.ActiveProcessLimit = plan.active_process_limit;
        ext.JobMemoryLimit = usize::try_from(plan.job_memory_bytes).unwrap_or(usize::MAX);
        if SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &ext as *const _ as *const c_void,
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        ) == 0
        {
            return Err(last_error("SetInformationJobObject(limits)"));
        }

        let mut cpu: JOBOBJECT_CPU_RATE_CONTROL_INFORMATION = zeroed();
        cpu.ControlFlags =
            JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP;
        cpu.Anonymous.CpuRate = plan.cpu_rate.clamp(1, 10_000);
        if SetInformationJobObject(
            job,
            JobObjectCpuRateControlInformation,
            &cpu as *const _ as *const c_void,
            size_of::<JOBOBJECT_CPU_RATE_CONTROL_INFORMATION>() as u32,
        ) == 0
        {
            return Err(last_error("SetInformationJobObject(cpu)"));
        }

        let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS {
            UIRestrictionsClass: plan.ui_restrictions,
        };
        if SetInformationJobObject(
            job,
            JobObjectBasicUIRestrictions,
            &ui as *const _ as *const c_void,
            size_of::<JOBOBJECT_BASIC_UI_RESTRICTIONS>() as u32,
        ) == 0
        {
            return Err(last_error("SetInformationJobObject(ui)"));
        }
    }
    Ok(())
}

/// Quote one argument the way the Microsoft C runtime parses it.
pub fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\x0b', '"']) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.push_str(&"\\".repeat(backslashes * 2));
    out.push('"');
    out
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

impl JobLauncher {
    /// Lets a session's container into its folders and to its program.
    /// `None` when the session has no container.
    fn let_in(&mut self, session: &str, program: &str) -> Result<Option<StartList>, LaunchError> {
        let admin = self.admin;
        let Some(session) = self.jobs.get_mut(session) else {
            return Err(LaunchError::new("spawn", "no session"));
        };
        let Some(container) = &session.container else {
            return Ok(None);
        };
        let program = Held::open(program.as_ref())?;
        let mut paths = session.folders.clone();
        let own = program.path.to_string_lossy();
        let own = places().program_access(&own).map(PathBuf::from);
        // A program in one of the folders can already be read, and a second
        // entry would take the right to change that folder away.
        paths.extend(
            own.filter(|own| {
                !session
                    .folders
                    .iter()
                    .any(|(folder, _)| own.starts_with(folder))
            })
            .map(|own| (own, false)),
        );
        let mut denied = Vec::new();
        for (path, write) in paths {
            match container.allow(&path, write) {
                Ok(()) => session.given.push(path),
                Err(error) if is_denied(&error) => denied.push((path, write)),
                Err(error) => return Err(error),
            }
        }
        if let Some((path, _)) = denied.first() {
            if !admin {
                let path = path.to_string_lossy();
                return Err(LaunchError::new(
                    "spawn",
                    format!(
                        "only an administrator can change who may open {}. Turn Admin on, then try again",
                        path.strip_prefix(r"\\?\").unwrap_or(&path)
                    ),
                ));
            }
            session.help.push(AdminHelp::ask(&container.name, &denied)?);
        }
        StartList::new(container).map(Some)
    }
}

impl SandboxLauncher for JobLauncher {
    fn prepare(&mut self, plan: &LaunchPlan) -> Result<(), LaunchError> {
        if self.jobs.contains_key(&plan.session) {
            return Err(LaunchError::new("prepare", "session already prepared"));
        }
        let handle = unsafe { CreateJobObjectW(null(), null()) };
        if handle.is_null() {
            return Err(last_error("CreateJobObjectW"));
        }
        let job = Job(handle);
        apply_limits(job.0, &plan.job)?;
        let (mut container, mut folders) = (None, Vec::new());
        if plan.contain_files {
            for grant in &plan.acl {
                let held = Held::open(grant.path.as_ref())?;
                if let Some(why) = places().too_wide(&held.path.to_string_lossy()) {
                    return Err(LaunchError::new("prepare", why));
                }
                folders.push((held.path, grant.write));
            }
            let Some((first, _)) = folders.first() else {
                return Err(LaunchError::new("prepare", "no folder to work in"));
            };
            container = Some(Container::for_folder(&first.to_string_lossy())?);
        }
        let session = Session {
            job,
            container,
            folders,
            given: Vec::new(),
            help: Vec::new(),
        };
        self.jobs.insert(plan.session.clone(), session);
        Ok(())
    }

    fn spawn(&mut self, session: &str, request: &LaunchRequest) -> Result<u32, LaunchError> {
        let job = self.job(session, "spawn")?;
        if request.program.contains('\0') || request.args.iter().any(|a| a.contains('\0')) {
            return Err(LaunchError::new("spawn", "arguments must not contain NUL"));
        }
        let mut line = quote_arg(&request.program);
        for a in &request.args {
            line.push(' ');
            line.push_str(&quote_arg(a));
        }
        let mut command = wide(&line);
        let app = wide(&request.program);
        let dir = request.working_dir.as_deref().map(wide);
        let mut contained = self.let_in(session, &request.program)?;
        unsafe {
            let mut si: STARTUPINFOEXW = zeroed();
            si.StartupInfo.cb = size_of::<STARTUPINFOW>() as u32;
            let mut extended = 0;
            if let Some(list) = &mut contained {
                si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
                si.lpAttributeList = list.pointer();
                extended = EXTENDED_STARTUPINFO_PRESENT;
            }
            let mut pi: PROCESS_INFORMATION = zeroed();
            let ok = CreateProcessW(
                app.as_ptr(),
                command.as_mut_ptr(),
                null(),
                null(),
                0,
                extended
                    | CREATE_SUSPENDED
                    | CREATE_NO_WINDOW
                    | CREATE_NEW_PROCESS_GROUP
                    | CREATE_UNICODE_ENVIRONMENT,
                null(),
                dir.as_ref().map(|d| d.as_ptr()).unwrap_or(null()),
                &si.StartupInfo,
                &mut pi,
            );
            if ok == 0 {
                return Err(last_error("CreateProcessW"));
            }
            if contained.is_some() && !is_contained(pi.hProcess) {
                TerminateProcess(pi.hProcess, 1);
                CloseHandle(pi.hThread);
                CloseHandle(pi.hProcess);
                return Err(LaunchError::new(
                    "spawn",
                    "Windows did not put the program in its container",
                ));
            }
            if AssignProcessToJobObject(job, pi.hProcess) == 0 {
                let err = last_error("AssignProcessToJobObject");
                // Never let an unconfined process run.
                TerminateProcess(pi.hProcess, 1);
                CloseHandle(pi.hThread);
                CloseHandle(pi.hProcess);
                return Err(err);
            }
            if ResumeThread(pi.hThread) == u32::MAX {
                let err = last_error("ResumeThread");
                TerminateProcess(pi.hProcess, 1);
                CloseHandle(pi.hThread);
                CloseHandle(pi.hProcess);
                return Err(err);
            }
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
            Ok(pi.dwProcessId)
        }
    }

    fn update_caps(&mut self, session: &str, job: &JobPlan) -> Result<(), LaunchError> {
        let handle = self.job(session, "update_caps")?;
        apply_limits(handle, job)
    }

    fn processes(&self, session: &str) -> Result<Vec<u32>, LaunchError> {
        let job = self.job(session, "processes")?;
        // Header (two u32) then usize PIDs; sized for the 256-process cap.
        let header_words = 8 / size_of::<usize>();
        let capacity = 1024usize;
        let mut buf = vec![0usize; header_words + capacity];
        unsafe {
            if QueryInformationJobObject(
                job,
                JobObjectBasicProcessIdList,
                buf.as_mut_ptr() as *mut c_void,
                (buf.len() * size_of::<usize>()) as u32,
                null_mut(),
            ) == 0
            {
                return Err(last_error("QueryInformationJobObject(pids)"));
            }
            let header = buf.as_ptr() as *const u32;
            let listed = *header.add(1) as usize;
            Ok(buf[header_words..header_words + listed.min(capacity)]
                .iter()
                .map(|p| *p as u32)
                .collect())
        }
    }

    fn soft_stop(&mut self, session: &str) -> Result<(), LaunchError> {
        // Processes have no console here (CREATE_NO_WINDOW), so there is no
        // console control event to send yet. The session manager's grace
        // period then ends early and the hard stop runs.
        self.job(session, "soft_stop").map(|_| ())
    }

    fn hard_stop(&mut self, session: &str) -> Result<(), LaunchError> {
        let job = self.job(session, "hard_stop")?;
        if unsafe { TerminateJobObject(job, 1) } == 0 {
            return Err(last_error("TerminateJobObject"));
        }
        Ok(())
    }

    fn sweep(&mut self, session: &str) -> Result<u32, LaunchError> {
        // Same-user backend: processes outside the job cannot be told apart
        // from the owner's own, so nothing is swept. Needs the separate account.
        self.job(session, "sweep").map(|_| 0)
    }

    fn teardown(&mut self, session: &str) -> Result<TeardownReport, LaunchError> {
        let Some(ended) = self.jobs.remove(session) else {
            let words = format!("no session {session}");
            return Err(LaunchError::new("teardown", words));
        };
        // Kill-on-close ends any leftovers.
        drop(ended.job);
        let mut report = TeardownReport::default();
        let Some(container) = ended.container else {
            return Ok(report);
        };
        let same = |other: &&mut Session| {
            let other = other.container.as_ref();
            other.is_some_and(|other| other.name == container.name)
        };
        if let Some(other) = self.jobs.values_mut().find(same) {
            // Another program still works in that folder; it cleans up later.
            other.given.extend(ended.given);
            other.help.extend(ended.help);
            return Ok(report);
        }
        let mut first_error = None;
        for path in ended.given {
            match container.forbid(&path) {
                Ok(()) => report.acl_grants_removed += 1,
                // Deleted meanwhile: nothing is left to put back.
                Err(_) if !path.exists() => {}
                Err(error) => {
                    first_error.get_or_insert(error);
                }
            }
        }
        first_error.map_or(Ok(report), Err)
    }
}
