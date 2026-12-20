//! Runs only on Windows (CI: windows-latest, MSVC). Uses `cmd.exe` and
//! `ping` to loopback as harmless long-running children. No windows are
//! created (CREATE_NO_WINDOW) and nothing system-wide changes.
#![cfg(windows)]

use sandbox_core::launcher::{LaunchRequest, SandboxLauncher};
use sandbox_core::plan::{plan, BrokerPorts};
use sandbox_core::policy::Profile;
use sandbox_core::windows::{quote_arg, JobLauncher};
use std::time::{Duration, Instant};

const PORTS: BrokerPorts = BrokerPorts {
    egress_proxy: 47001,
    inference: 47002,
};

fn cmd() -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    format!(r"{root}\System32\cmd.exe")
}

fn sleeper() -> LaunchRequest {
    LaunchRequest {
        program: cmd(),
        args: vec!["/d".into(), "/c".into(), "ping -n 60 127.0.0.1 >NUL".into()],
        working_dir: None,
    }
}

fn wait_until(mut f: impl FnMut() -> bool, ms: u64) -> bool {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    f()
}

#[test]
fn limits_are_applied_and_read_back() {
    let p = Profile::standard("std", r"C:\sandbox-test");
    let lp = plan(&p, "limits", PORTS);
    let mut l = JobLauncher::new();
    l.prepare(&lp).unwrap();
    let applied = l.applied_limits("limits").unwrap();
    assert_eq!(applied.cpu_rate, 5000);
    assert_eq!(applied.cpu_control_flags & 0x5, 0x5, "enable + hard cap");
    assert_eq!(applied.active_process_limit, 256);
    assert_eq!(applied.job_memory_bytes, 4096 * 1024 * 1024);
    assert_eq!(applied.ui_restrictions, 0xFF);
    assert_ne!(applied.limit_flags & 0x2000, 0, "kill on job close");
    l.teardown("limits").unwrap();
}

#[test]
fn caps_can_change_while_running() {
    let p = Profile::standard("std", r"C:\sandbox-test");
    let mut l = JobLauncher::new();
    l.prepare(&plan(&p, "caps", PORTS)).unwrap();
    l.update_caps("caps", &plan(&p.for_gaming_mode(), "caps", PORTS).job)
        .unwrap();
    assert_eq!(l.applied_limits("caps").unwrap().cpu_rate, 1000);
    l.teardown("caps").unwrap();
}

#[test]
fn hard_stop_kills_the_whole_tree() {
    let p = Profile::standard("std", r"C:\sandbox-test");
    let mut l = JobLauncher::new();
    l.prepare(&plan(&p, "stop", PORTS)).unwrap();
    let pid = l.spawn("stop", &sleeper()).unwrap();
    assert!(pid > 0);
    // cmd.exe starts ping.exe: both are in the job (no breakaway).
    assert!(
        wait_until(|| l.processes("stop").unwrap().len() >= 2, 5000),
        "child joined the job"
    );
    let started = Instant::now();
    l.hard_stop("stop").unwrap();
    assert!(
        wait_until(|| l.processes("stop").unwrap().is_empty(), 2000),
        "all processes gone"
    );
    let elapsed = started.elapsed();
    eprintln!("hard stop cleared the job in {elapsed:?} (CI runner, not the owner's PC)");
    l.teardown("stop").unwrap();
}

#[test]
fn closing_the_job_kills_leftovers() {
    let p = Profile::standard("std", r"C:\sandbox-test");
    let mut l = JobLauncher::new();
    l.prepare(&plan(&p, "close", PORTS)).unwrap();
    let pid = l.spawn("close", &sleeper()).unwrap();
    l.teardown("close").unwrap();
    // The process handle is gone with the job; check through tasklist.
    let alive = || {
        let out = std::process::Command::new(cmd())
            .args(["/d", "/c", &format!("tasklist /FI \"PID eq {pid}\" /NH")])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).contains(&pid.to_string())
    };
    assert!(
        wait_until(|| !alive(), 3000),
        "kill-on-close ended pid {pid}"
    );
}

#[test]
fn process_limit_blocks_extra_children() {
    let mut p = Profile::standard("std", r"C:\sandbox-test");
    p.caps.max_processes = 1;
    let mut l = JobLauncher::new();
    l.prepare(&plan(&p, "limit", PORTS)).unwrap();
    l.spawn("limit", &sleeper()).unwrap();
    // cmd.exe is the one allowed process; its ping child cannot start, so the
    // job never holds more than one process.
    std::thread::sleep(Duration::from_millis(500));
    assert!(l.processes("limit").unwrap().len() <= 1);
    l.hard_stop("limit").unwrap();
    l.teardown("limit").unwrap();
}

#[test]
fn quoting_matches_the_c_runtime_rules() {
    assert_eq!(quote_arg("plain"), "plain");
    assert_eq!(quote_arg(""), "\"\"");
    assert_eq!(quote_arg("a b"), "\"a b\"");
    assert_eq!(quote_arg("say \"hi\""), "\"say \\\"hi\\\"\"");
    assert_eq!(
        quote_arg(r"C:\dir with space\"),
        "\"C:\\dir with space\\\\\""
    );
}
