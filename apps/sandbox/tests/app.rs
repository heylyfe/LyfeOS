use sandbox_core::app::{start_question, AppController, STRICT_WARNING, UNAVAILABLE_PROTECTIONS};
use sandbox_core::fake::{FakeClock, FakeLauncher};
use sandbox_core::policy::ProfileKind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(1);

fn controller() -> (AppController<FakeLauncher, FakeClock>, PathBuf) {
    controller_with(FakeLauncher::new())
}

fn controller_with(launcher: FakeLauncher) -> (AppController<FakeLauncher, FakeClock>, PathBuf) {
    let unique = NEXT.fetch_add(1, Ordering::Relaxed);
    let root =
        std::env::temp_dir().join(format!("sandbox-app-test-{}-{unique}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let audit = root.join("audit.jsonl");
    let app = AppController::new(launcher, FakeClock::at(1000), audit.clone()).unwrap();
    (app, root)
}

#[test]
fn standard_start_lists_the_process_and_audit_events() {
    let (mut app, root) = controller();
    let id = app
        .start("/work/project", "/bin/agent", ProfileKind::Standard)
        .unwrap();
    let running = app.running();
    assert_eq!(running.len(), 1);
    assert_eq!(running[0].id, id);
    assert_eq!(running[0].kind, ProfileKind::Standard);
    assert_eq!(running[0].pids.len(), 1);
    assert_eq!(running[0].cpu_percent, 50);
    assert_eq!(running[0].memory_mib, 4096);
    let log = app.log().unwrap();
    assert!(log
        .iter()
        .any(|line| line.text == "Standard session started"));
    assert!(log
        .iter()
        .any(|line| line.text.contains("agent started · PID")));
    let rows = app.rows();
    assert!(rows.iter().any(|(label, _)| label == "Included"));
    assert!(rows.iter().any(|(label, value)| {
        label == "Not included" && value.contains("file · network · input")
    }));
    assert!(rows.iter().any(|(label, value)| {
        label.starts_with("Session ·") && value.contains("50% CPU · 4 GiB")
    }));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn strict_uses_tighter_caps_but_says_its_protections_are_missing() {
    let (mut app, root) = controller();
    app.start("/work/untrusted", "/bin/agent", ProfileKind::Strict)
        .unwrap();
    let running = app.running();
    assert_eq!(running[0].kind, ProfileKind::Strict);
    assert_eq!(running[0].cpu_percent, 25);
    assert_eq!(running[0].memory_mib, 2048);
    assert!(STRICT_WARNING.contains("NOT available"));
    assert!(STRICT_WARNING.contains("no throwaway account"));
    assert!(STRICT_WARNING.contains("selected folder remains writable"));
    let question = start_question(ProfileKind::Strict);
    assert!(question.contains("Start this program anyway?"));
    assert!(question.contains("Low integrity"));
    assert!(
        UNAVAILABLE_PROTECTIONS.contains("No firewall or Windows security settings are changed")
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn stop_everything_stops_multiple_sessions_and_logs_the_stop() {
    let (mut app, root) = controller();
    app.start("/work/a", "/bin/a", ProfileKind::Standard)
        .unwrap();
    app.start("/work/b", "/bin/b", ProfileKind::Strict).unwrap();
    assert_eq!(app.running().len(), 2);
    assert!(app.stop_all("test button").is_empty());
    assert!(!app.has_sessions());
    assert!(app.running().is_empty());
    let log = app.log().unwrap();
    assert_eq!(
        log.iter()
            .filter(|line| line.text.contains("Stop · test button"))
            .count(),
        2
    );
    assert_eq!(
        log.iter()
            .filter(|line| line.text == "Session closed")
            .count(),
        2
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn missing_or_relative_inputs_never_reach_the_launcher() {
    let (mut app, root) = controller();
    assert!(app.start("", "/bin/agent", ProfileKind::Standard).is_err());
    assert!(app.start("/work", "agent", ProfileKind::Standard).is_err());
    assert!(app
        .start("/work", "/bin/agent", ProfileKind::Standard)
        .is_ok());
    assert_eq!(app.running().len(), 1);
    assert!(app.stop_all("test cleanup").is_empty());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn stop_does_not_wait_for_a_soft_stop_this_backend_cannot_send() {
    let mut launcher = FakeLauncher::new();
    launcher.next_ignores_soft_stop = true;
    let (mut app, root) = controller_with(launcher);
    app.start("/work", "/bin/stubborn", ProfileKind::Standard)
        .unwrap();
    assert!(app.stop_all("test button").is_empty());
    assert!(app
        .log()
        .unwrap()
        .iter()
        .any(|line| line.text.contains("Stop · test button · 0 ms")));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn windows_paths_are_accepted_by_the_cross_platform_controller() {
    let (mut app, root) = controller();
    app.start(
        r"D:\LyfeOS\work\demo",
        r"C:\Tools\agent.exe",
        ProfileKind::Standard,
    )
    .unwrap();
    assert_eq!(app.running().len(), 1);
    assert!(app
        .log()
        .unwrap()
        .iter()
        .any(|line| line.text.contains("agent.exe started · PID")));
    assert!(app.stop_all("test cleanup").is_empty());
    std::fs::remove_dir_all(root).unwrap();
}
