#![cfg(feature = "test-workers")]

#[cfg(any(target_os = "linux", windows))]
use automation_core::Value;
use automation_core::{
    Action, ActionError, ActionId, ActionKind, ActionPolicy, ActionPreview, Approval, Core,
    ExplicitConsent, MemoryAuditLog, Permission, Plan, ProcessWorkerLauncher, RunStatus, Trigger,
};
use std::sync::Arc;

#[cfg(any(target_os = "linux", windows))]
use std::fs;
#[cfg(any(target_os = "linux", windows))]
use std::path::{Path, PathBuf};
#[cfg(any(target_os = "linux", windows))]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(any(target_os = "linux", windows))]
use std::thread;
#[cfg(any(target_os = "linux", windows))]
use std::time::{Duration, Instant};

struct FakePolicy {
    permission: Permission,
}

impl ActionPolicy for FakePolicy {
    fn required_permission(&self, _action: &Action) -> Result<Permission, ActionError> {
        Ok(self.permission.clone())
    }

    fn describe(&self, action: &Action) -> Result<ActionPreview, ActionError> {
        Ok(ActionPreview {
            summary: format!("Fake process {}", action.id),
            undo_notes: "Fake processes have no side effects to undo.".to_owned(),
        })
    }
}

fn permission(kind: &str) -> Permission {
    Permission::new(format!("capability:{kind}"), format!("resource:{kind}"))
}

fn action(id: &str, kind: &str) -> Action {
    Action::new(
        ActionId::from(id),
        ActionKind::from(kind),
        permission(kind),
        format!("Reason for {id}"),
    )
}

fn plan(action: Action) -> Plan {
    Plan::new(
        "process-plan",
        "Process worker test",
        Trigger::manual("process-trigger", "Explicit process test"),
        vec![action],
    )
}

fn launcher() -> ProcessWorkerLauncher {
    ProcessWorkerLauncher::new(env!("CARGO_BIN_EXE_automation-fake-worker"))
}

fn core(kind: &str) -> Core {
    let mut builder = Core::builder(Arc::new(MemoryAuditLog::default()));
    builder
        .register_action(
            ActionKind::from(kind),
            Arc::new(FakePolicy {
                permission: permission(kind),
            }),
            Arc::new(launcher()),
        )
        .unwrap();
    builder.build()
}

fn approve(core: &Core, plan: &Plan) -> Approval {
    let ids: Vec<ActionId> = plan
        .actions
        .iter()
        .map(|action| action.id.clone())
        .collect();
    core.approval_authority()
        .approve(plan, &ids, ExplicitConsent::new("process-test"))
        .unwrap()
}

#[test]
fn process_worker_executes_a_typed_request() {
    let core = core("fake.success");
    let plan = plan(action("action-1", "fake.success"));
    let approval = approve(&core, &plan);

    let report = core.api().start(approval).unwrap().wait();

    assert_eq!(report.status, RunStatus::Succeeded);
    assert_eq!(
        report.actions[0].output.as_ref().unwrap().message,
        "fake process completed"
    );
}

#[test]
fn process_worker_failure_is_returned_to_the_engine() {
    let core = core("fake.failure");
    let plan = plan(action("action-1", "fake.failure"));
    let approval = approve(&core, &plan);

    let report = core.api().start(approval).unwrap().wait();

    assert_eq!(report.status, RunStatus::Failed);
    assert!(report.error.unwrap().contains("fake process failure"));
}

#[test]
fn process_worker_without_a_response_fails_safely() {
    let core = core("fake.no_response");
    let plan = plan(action("action-1", "fake.no_response"));
    let approval = approve(&core, &plan);

    let report = core.api().start(approval).unwrap().wait();

    assert_eq!(report.status, RunStatus::Failed);
    assert!(report.error.is_some());
}

#[cfg(target_os = "linux")]
#[test]
fn emergency_stop_kills_the_worker_process_group() {
    assert_emergency_stop_kills_worker_tree("process-group");
}

#[cfg(windows)]
#[test]
fn emergency_stop_kills_the_worker_job_object() {
    assert_emergency_stop_kills_worker_tree("job-object");
}

#[cfg(any(target_os = "linux", windows))]
fn assert_emergency_stop_kills_worker_tree(label: &str) {
    let directory = TestDirectory::new(label);
    let pid_path = directory.path.join("pids");
    let core = core("fake.block");
    let plan = plan(action("action-1", "fake.block").with_input(
        "pid_file",
        Value::Text(pid_path.to_string_lossy().into_owned()),
    ));
    let approval = approve(&core, &plan);
    let api = core.api();
    let run = api.start(approval).unwrap();
    let pids = match wait_for_pids(&pid_path) {
        Ok(pids) => pids,
        Err(error) => {
            let _ = api.emergency_stop();
            let _ = run.wait();
            panic!("fake worker did not write process IDs: {error}");
        }
    };

    api.emergency_stop().unwrap();
    let report = run.wait();

    assert_eq!(report.status, RunStatus::EmergencyStopped);
    wait_for_process_exit(pids.0);
    wait_for_process_exit(pids.1);
}

#[cfg(any(target_os = "linux", windows))]
struct TestDirectory {
    path: PathBuf,
}

#[cfg(any(target_os = "linux", windows))]
impl TestDirectory {
    fn new(label: &str) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "automation-{label}-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self { path }
    }
}

#[cfg(any(target_os = "linux", windows))]
impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[cfg(any(target_os = "linux", windows))]
fn wait_for_pids(path: &Path) -> Result<(u32, u32), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(contents) = fs::read_to_string(path) {
            let pids: Vec<u32> = contents
                .split_whitespace()
                .filter_map(|value| value.parse().ok())
                .collect();
            if pids.len() == 2 {
                return Ok((pids[0], pids[1]));
            }
        }
        if Instant::now() >= deadline {
            return Err("timed out waiting for the pid file".to_owned());
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(target_os = "linux")]
fn wait_for_process_exit(pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match fs::read_to_string(format!("/proc/{pid}/stat")) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
            Ok(stat) => {
                let state = stat
                    .rsplit(") ")
                    .next()
                    .and_then(|rest| rest.chars().next());
                if state == Some('Z') {
                    return;
                }
            }
            Err(_) => return,
        }
        if Instant::now() >= deadline {
            panic!("process {pid} is still running after emergency stop");
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(windows)]
fn wait_for_process_exit(pid: u32) {
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_INVALID_PARAMETER, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let exited = unsafe {
            let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if process.is_null() {
                GetLastError() == ERROR_INVALID_PARAMETER
            } else {
                let result = WaitForSingleObject(process, 0);
                CloseHandle(process);
                result == WAIT_OBJECT_0
            }
        };
        if exited {
            return;
        }
        if Instant::now() >= deadline {
            panic!("process {pid} is still running after emergency stop");
        }
        thread::sleep(Duration::from_millis(10));
    }
}
