use sandbox_core::audit::{verify_chain, AuditEvent, MemorySink};
use sandbox_core::fake::{FakeClock, FakeLauncher};
use sandbox_core::launcher::LaunchRequest;
use sandbox_core::plan::BrokerPorts;
use sandbox_core::policy::*;
use sandbox_core::session::*;
use sandbox_core::tools::sha256_hex;

type Mgr = SessionManager<FakeLauncher, MemorySink, FakeClock>;

fn mgr() -> Mgr {
    SessionManager::new(
        FakeLauncher::new(),
        MemorySink::new(),
        FakeClock::at(1_000_000),
        BrokerPorts {
            egress_proxy: 47001,
            inference: 47002,
        },
    )
}

fn req(p: &str) -> LaunchRequest {
    LaunchRequest {
        program: p.into(),
        args: vec![],
        working_dir: None,
    }
}

fn standard() -> Profile {
    Profile::standard("t3code", r"D:\LyfeOS\sandbox\work\demo")
}

fn strict() -> Profile {
    Profile::strict("untrusted", r"D:\src\repo", r"D:\LyfeOS\sandbox\scratch\x")
}

#[test]
fn invalid_profiles_never_reach_the_launcher() {
    let mut m = mgr();
    let mut p = strict();
    p.network = NetworkPolicy::On;
    assert!(matches!(
        m.start("s1", p),
        Err(SessionError::InvalidProfile(_))
    ));
    assert!(m.launcher().calls.is_empty());
    assert!(m.audit().lines().is_empty());
}

#[test]
fn start_spawn_and_audit() {
    let mut m = mgr();
    m.start("s1", standard()).unwrap();
    let pid = m.spawn("s1", &req("t3.exe")).unwrap();
    assert!(matches!(
        m.start("s1", standard()),
        Err(SessionError::AlreadyRunning(_))
    ));
    let events = m.audit().events();
    assert!(matches!(events[0], AuditEvent::SessionStarted { .. }));
    assert_eq!(
        events[1],
        AuditEvent::ProcessStarted {
            session: "s1".into(),
            pid,
            image: "t3.exe".into()
        }
    );
    assert_eq!(verify_chain(m.audit().lines()), Ok(2));
}

#[test]
fn process_limit_is_enforced_by_the_launcher() {
    let mut m = mgr();
    let mut p = standard();
    p.caps.max_processes = 2;
    m.start("s1", p).unwrap();
    m.spawn("s1", &req("a")).unwrap();
    m.spawn("s1", &req("b")).unwrap();
    assert!(matches!(
        m.spawn("s1", &req("c")),
        Err(SessionError::Launch(_))
    ));
}

#[test]
fn never_grantable_requests_are_denied_without_asking() {
    let mut m = mgr();
    m.start("s1", standard()).unwrap();
    for r in [
        GrantRequest::InjectInputIntoOwnerSession,
        GrantRequest::Administrator,
    ] {
        assert!(matches!(m.decide("s1", &r).unwrap(), Decision::Deny(_)));
        // Even an "approval" cannot grant it.
        assert!(matches!(
            m.resolve_grant("s1", r, true),
            Err(SessionError::Denied(_))
        ));
    }
}

#[test]
fn strict_denies_network_gpu_clipboard_writes_and_network_tools() {
    let mut m = mgr();
    m.start("s1", strict()).unwrap();
    for r in [
        GrantRequest::NetworkOn,
        GrantRequest::NetworkAllowlist(vec!["crates.io".into()]),
        GrantRequest::Gpu(GpuChoice::Igpu),
        GrantRequest::Clipboard,
        GrantRequest::FsWrite(r"D:\x".into()),
        GrantRequest::Tool("obscura".into()),
    ] {
        assert!(
            matches!(m.decide("s1", &r).unwrap(), Decision::Deny(_)),
            "{r:?}"
        );
    }
    assert_eq!(
        m.decide("s1", &GrantRequest::Tool("ripgrep".into()))
            .unwrap(),
        Decision::NeedsConsent
    );
}

#[test]
fn owner_consent_is_required_and_applied() {
    let mut m = mgr();
    m.start("s1", standard()).unwrap();
    let r = GrantRequest::NetworkAllowlist(vec!["*.crates.io".into()]);
    assert_eq!(m.decide("s1", &r).unwrap(), Decision::NeedsConsent);
    assert!(!m.resolve_grant("s1", r.clone(), false).unwrap());
    assert_eq!(m.profile("s1").unwrap().network, NetworkPolicy::Off);
    assert!(m.resolve_grant("s1", r, true).unwrap());
    assert_eq!(
        m.profile("s1").unwrap().network,
        NetworkPolicy::Allowlist(vec!["*.crates.io".into()])
    );
    assert_eq!(m.current_plan("s1").unwrap().egress_proxy_port, Some(47001));
    let decided: Vec<_> = m
        .audit()
        .events()
        .into_iter()
        .filter_map(|e| match e {
            AuditEvent::GrantDecided { allowed, by, .. } => Some((allowed, by)),
            _ => None,
        })
        .collect();
    assert_eq!(
        decided,
        vec![(false, "owner".to_string()), (true, "owner".to_string())]
    );
}

#[test]
fn dgpu_is_refused_in_gaming_mode() {
    let mut m = mgr();
    m.start("s1", standard()).unwrap();
    m.set_gaming_mode(true).unwrap();
    assert!(matches!(
        m.decide("s1", &GrantRequest::Gpu(GpuChoice::Dgpu)).unwrap(),
        Decision::Deny(_)
    ));
    m.set_gaming_mode(false).unwrap();
    assert_eq!(
        m.decide("s1", &GrantRequest::Gpu(GpuChoice::Dgpu)).unwrap(),
        Decision::NeedsConsent
    );
}

#[test]
fn gaming_mode_updates_running_caps_and_restores_them() {
    let mut m = mgr();
    m.start("a", standard()).unwrap();
    m.start("b", strict()).unwrap();
    m.set_gaming_mode(true).unwrap();
    assert_eq!(
        m.launcher().session("a").job.as_ref().unwrap().cpu_rate,
        1000
    );
    assert_eq!(
        m.launcher().session("b").job.as_ref().unwrap().cpu_rate,
        500
    );
    m.set_gaming_mode(false).unwrap();
    assert_eq!(
        m.launcher().session("a").job.as_ref().unwrap().cpu_rate,
        5000
    );
    assert_eq!(
        m.launcher().session("b").job.as_ref().unwrap().cpu_rate,
        2500
    );
    let changes = m
        .audit()
        .events()
        .iter()
        .filter(|e| matches!(e, AuditEvent::CapsChanged { .. }))
        .count();
    assert_eq!(changes, 4);
}

#[test]
fn emergency_stop_kills_everything_and_records_it() {
    let mut m = mgr();
    m.soft_grace_ms = 1000;
    m.start("s1", strict()).unwrap();
    m.spawn("s1", &req("build.exe")).unwrap();
    m.launcher_mut().next_ignores_soft_stop = true;
    m.spawn("s1", &req("stubborn.exe")).unwrap();
    m.launcher_mut()
        .add_escaped_process("s1", "scheduled-task.exe");

    let report = m.emergency_stop("s1", "hotkey").unwrap();
    assert!(!report.exited_on_soft_stop);
    assert_eq!(report.survivors_after_hard_stop, 0);
    assert_eq!(report.swept, 1, "the process outside the job is swept");
    assert!(
        report.teardown.account_deleted,
        "strict throwaway account is deleted"
    );
    assert!(report.millis_to_clear >= 1000 && report.millis_to_clear <= 1100);
    assert!(m.launcher().session("s1").processes.is_empty());
    assert!(m.launcher().session("s1").torn_down);
    assert!(m.session_ids().is_empty());

    let calls = &m.launcher().calls;
    let order: Vec<_> = calls
        .iter()
        .filter(|c| c.ends_with(" s1") && !c.starts_with("prepare"))
        .cloned()
        .collect();
    assert_eq!(
        order,
        vec!["soft_stop s1", "hard_stop s1", "sweep s1", "teardown s1"]
    );

    let events = m.audit().events();
    assert!(
        matches!(events[events.len() - 2], AuditEvent::EmergencyStop { ref trigger, swept: 1, .. } if trigger == "hotkey")
    );
    assert_eq!(
        events.last().unwrap(),
        &AuditEvent::SessionEnded {
            session: "s1".into()
        }
    );
    assert!(verify_chain(m.audit().lines()).is_ok());
}

#[test]
fn soft_stop_that_works_ends_early() {
    let mut m = mgr();
    m.start("s1", standard()).unwrap();
    m.spawn("s1", &req("polite.exe")).unwrap();
    let report = m.emergency_stop("s1", "tray").unwrap();
    assert!(report.exited_on_soft_stop);
    assert_eq!(report.millis_to_clear, 0);
}

#[test]
fn later_stop_steps_run_even_if_hard_stop_fails() {
    let mut m = mgr();
    m.start("s1", standard()).unwrap();
    m.launcher_mut().next_ignores_soft_stop = true;
    m.spawn("s1", &req("x.exe")).unwrap();
    m.launcher_mut().fail_hard_stop = Some("simulated".into());
    let err = m.emergency_stop("s1", "hotkey").unwrap_err();
    assert!(matches!(err, SessionError::Launch(ref e) if e.operation == "hard_stop"));
    // Sweep and teardown still ran, and the stop was audited.
    assert!(m.launcher().calls.contains(&"sweep s1".to_string()));
    assert!(m.launcher().calls.contains(&"teardown s1".to_string()));
    assert!(m
        .audit()
        .events()
        .iter()
        .any(|e| matches!(e, AuditEvent::EmergencyStop { .. })));
}

#[test]
fn stop_all_stops_every_session() {
    let mut m = mgr();
    m.start("a", standard()).unwrap();
    m.start("b", strict()).unwrap();
    let results = m.stop_all("hotkey");
    assert_eq!(results.len(), 2);
    assert!(results.iter().all(|r| r.is_ok()));
    assert!(m.session_ids().is_empty());
}

#[test]
fn tools_are_pinned_checked_and_audited() {
    let mut m = mgr();
    m.start("s1", standard()).unwrap();
    let bin = b"rg build";
    let pin = sha256_hex(bin);
    m.start_tool(
        "s1",
        "ripgrep",
        r"D:\LyfeOS\sandbox\tools\rg.exe",
        bin,
        &pin,
        &["TODO".to_string()],
    )
    .unwrap();
    let wrong = m.start_tool("s1", "ripgrep", "rg.exe", b"tampered", &pin, &[]);
    assert!(matches!(wrong, Err(SessionError::Tool(_))));
    let stealth = m.start_tool(
        "s1",
        "obscura",
        "obscura.exe",
        bin,
        &pin,
        &["--stealth".to_string()],
    );
    assert!(matches!(stealth, Err(SessionError::Tool(_))));
    let events = m.audit().events();
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, AuditEvent::ToolStarted { .. }))
            .count(),
        1
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, AuditEvent::ToolRefused { .. }))
            .count(),
        2
    );
}

#[test]
fn gaming_mode_rewrites_tool_network_cap_but_keeps_proxy() {
    let mut m = mgr();
    let mut p = standard();
    p.network = NetworkPolicy::Allowlist(vec!["docs.rs".into()]);
    p.tools.push("obscura".into());
    m.start("s1", p).unwrap();
    m.set_gaming_mode(true).unwrap();
    assert_eq!(
        m.current_plan("s1").unwrap().job.net_bytes_per_sec,
        Some(Caps::GAMING_NET_BYTES_PER_SEC)
    );
    let bin = b"obscura";
    let pid = m
        .start_tool(
            "s1",
            "obscura",
            "obscura.exe",
            bin,
            &sha256_hex(bin),
            &["mcp".to_string()],
        )
        .unwrap();
    let proc = m
        .launcher()
        .session("s1")
        .processes
        .iter()
        .find(|p| p.pid == pid)
        .unwrap()
        .clone();
    assert_eq!(proc.args, vec!["--proxy", "http://127.0.0.1:47001", "mcp"]);
}
