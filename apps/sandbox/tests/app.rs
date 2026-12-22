use sandbox_core::app::{limits, start_question, AppController, PROTECTIONS};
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
        .start("/work/project", "/bin/agent", ProfileKind::Standard, false)
        .unwrap();
    let running = app.running();
    assert_eq!(running.len(), 1);
    assert_eq!(running[0].id, id);
    assert_eq!(running[0].kind, ProfileKind::Standard);
    assert_eq!(running[0].pids.len(), 1);
    assert_eq!(running[0].cpu_percent, 50);
    assert_eq!(running[0].memory_mib, 4096);
    assert_eq!(running[0].program, "agent");
    assert_eq!(running[0].folder, "/work/project");
    let log = app.log().unwrap();
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].text, "agent started");
    assert_eq!(log[0].detail, "Standard");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn strict_uses_tighter_caps_but_says_its_protections_are_missing() {
    let (mut app, root) = controller();
    app.start("/work/untrusted", "/bin/agent", ProfileKind::Strict, false)
        .unwrap();
    let running = app.running();
    assert_eq!(running[0].kind, ProfileKind::Strict);
    assert_eq!(running[0].cpu_percent, 25);
    assert_eq!(running[0].memory_mib, 2048);
    assert!(limits(ProfileKind::Strict).starts_with("25%"));
    let question = start_question(ProfileKind::Strict, "/bin/agent", None);
    assert!(question.contains("only makes the processor and memory limits tighter"));
    assert!(question.contains("delete all your files"));
    let question = start_question(ProfileKind::Standard, "/bin/agent", Some("/work"));
    assert!(question.contains("files in /work, but not your other files"));
    let missing = PROTECTIONS.iter().filter(|one| !one.on).count();
    assert_eq!(missing, 2);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn stop_everything_stops_multiple_sessions_and_logs_the_stop() {
    let (mut app, root) = controller();
    app.start("/work/a", "/bin/a", ProfileKind::Standard, false)
        .unwrap();
    app.start("/work/b", "/bin/b", ProfileKind::Strict, false)
        .unwrap();
    assert_eq!(app.running().len(), 2);
    assert!(app.stop_all("test button").is_empty());
    assert!(!app.has_sessions());
    assert!(app.running().is_empty());
    let log = app.log().unwrap();
    assert_eq!(
        log.iter()
            .filter(|line| line.text.ends_with("stopped") && line.detail == "test button")
            .count(),
        2
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn missing_or_relative_inputs_never_reach_the_launcher() {
    let (mut app, root) = controller();
    assert!(app
        .start("", "/bin/agent", ProfileKind::Standard, false)
        .is_err());
    assert!(app
        .start("/work", "agent", ProfileKind::Standard, false)
        .is_err());
    assert!(app
        .start("/work", "/bin/agent", ProfileKind::Standard, false)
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
    app.start("/work", "/bin/stubborn", ProfileKind::Standard, false)
        .unwrap();
    assert!(app.stop_all("test button").is_empty());
    assert!(std::fs::read_to_string(root.join("audit.jsonl"))
        .unwrap()
        .contains(r#""millis_to_clear":0"#));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn windows_paths_are_accepted_by_the_cross_platform_controller() {
    let (mut app, root) = controller();
    app.start(
        r"D:\LyfeOS\work\demo",
        r"C:\Tools\agent.exe",
        ProfileKind::Standard,
        false,
    )
    .unwrap();
    assert_eq!(app.running().len(), 1);
    assert!(app
        .log()
        .unwrap()
        .iter()
        .any(|line| line.text == "agent.exe started"));
    assert!(app.stop_all("test cleanup").is_empty());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_log_is_empty_before_the_first_program() {
    let (app, root) = controller();
    assert_eq!(app.log(), Ok(Vec::new()));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_damaged_log_is_kept_and_a_new_one_started() {
    let (app, root) = controller();
    drop(app);
    let audit = root.join("audit.jsonl");
    std::fs::write(&audit, "not a record\n").unwrap();
    let mut app =
        AppController::new(FakeLauncher::new(), FakeClock::at(1000), audit.clone()).unwrap();
    let aside = app.damaged_log.clone().unwrap();
    assert_eq!(std::fs::read_to_string(aside).unwrap(), "not a record\n");
    app.start("/work", "/bin/agent", ProfileKind::Standard, false)
        .unwrap();
    assert_eq!(app.log().unwrap().len(), 1);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_program_that_ended_leaves_the_list() {
    let (mut app, root) = controller();
    let id = app
        .start("/work", "/bin/a", ProfileKind::Standard, false)
        .unwrap();
    app.start("/work", "/bin/b", ProfileKind::Standard, false)
        .unwrap();
    assert!(app.clear_ended().is_empty());
    app.launcher_mut()
        .sessions
        .get_mut(&id)
        .unwrap()
        .processes
        .clear();
    assert_eq!(app.clear_ended(), ["a"]);
    assert_eq!(app.running().len(), 1);
    assert_eq!(app.log().unwrap()[0].text, "a ended");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_whole_drive_is_refused_in_plain_words() {
    let (mut app, root) = controller();
    let error = app
        .start(r"D:\", r"C:\Tools\agent.exe", ProfileKind::Standard, false)
        .unwrap_err();
    assert!(error.contains("not a whole drive"), "{error}");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_folder_with_a_trailing_slash_still_has_a_name() {
    assert_eq!(sandbox_core::app::file_name(r"C:\work\demo\"), "demo");
}

#[test]
fn file_protection_reaches_the_launcher() {
    let (mut app, root) = controller();
    let id = app
        .start("/work", "/bin/a", ProfileKind::Standard, true)
        .unwrap();
    assert!(app.running()[0].protected);
    let plan = app.launcher_mut().sessions[&id].plan.clone().unwrap();
    assert!(plan.contain_files);
    assert_eq!(plan.acl.len(), 1);
    assert_eq!(plan.acl[0].path, "/work");
    std::fs::remove_dir_all(root).unwrap();
}
