use std::fs;
use workspaces_app::{
    apply_setup, blank_workspace, capture_current, free_name, undo_setup, SetupStore,
};
use workspaces_core::{
    DenyList, FakeDesktop, FakeWindow, History, Monitor, Rect, Rule, WindowId, WindowState,
    Workspace,
};

fn monitor() -> Monitor {
    Monitor {
        device_path: "virtual:main".to_owned(),
        bounds: Rect::new(0, 0, 1920, 1080),
        work_area: Rect::new(0, 0, 1920, 1040),
        dpi: 96,
        primary: true,
    }
}

fn workspace(name: &str) -> Workspace {
    blank_workspace(name, &[monitor()]).unwrap()
}

fn names(store: &SetupStore) -> Vec<String> {
    store
        .load()
        .unwrap()
        .setups
        .into_iter()
        .map(|saved| saved.workspace.name)
        .collect()
}

#[test]
fn create_rename_edit_delete_and_reload() {
    let folder = tempfile::tempdir().unwrap();
    let store = SetupStore::new(folder.path().join("setups"));
    let coding = store.create(&workspace("Coding")).unwrap();
    let study = store.create(&workspace("Study")).unwrap();
    assert_eq!(names(&store), ["Coding", "Study"]);
    assert_eq!(free_name(names(&store).into_iter()), "New setup 1");

    let error = store.rename(&coding, "study").unwrap_err();
    assert!(error.contains("Nothing changed"), "{error}");
    assert_eq!(names(&store), ["Coding", "Study"]);

    let renamed = store.rename(&coding, "Focus").unwrap();
    assert_eq!(renamed.path, coding.path);
    assert_eq!(names(&store), ["Focus", "Study"]);

    let mut edited = renamed.workspace.clone();
    edited.rules.push(Rule {
        exe: "Code.exe".to_owned(),
        class: None,
        title: None,
        last_title: None,
        app_id: None,
        monitor: "m1".to_owned(),
        zone: 0,
    });
    store.save(&renamed.path, &edited).unwrap();
    let loaded = store.load().unwrap();
    assert_eq!(loaded.setups[0].workspace.rules.len(), 1);
    assert_eq!(fs::read_to_string(&renamed.path).unwrap(), edited.to_toml());

    store.delete(&study).unwrap();
    assert_eq!(names(&store), ["Focus"]);
    assert!(!study.path.exists());
}

#[test]
fn invalid_and_duplicate_files_are_skipped_with_a_clear_message() {
    let folder = tempfile::tempdir().unwrap();
    let store = SetupStore::new(folder.path().to_owned());
    store.create(&workspace("Coding")).unwrap();
    fs::write(folder.path().join("broken.toml"), "not valid = [").unwrap();
    fs::write(
        folder.path().join("duplicate.toml"),
        workspace("coding").to_toml(),
    )
    .unwrap();
    fs::write(folder.path().join("notes.txt"), "leave this alone").unwrap();

    let loaded = store.load().unwrap();
    assert_eq!(loaded.setups.len(), 1);
    assert_eq!(loaded.problems.len(), 2);
    assert!(loaded
        .problems
        .iter()
        .any(|problem| problem.contains("broken.toml")));
    assert!(loaded.problems.iter().any(|problem| {
        problem.contains("duplicate.toml") && problem.contains("two workspaces")
    }));
    assert_eq!(
        fs::read_to_string(folder.path().join("notes.txt")).unwrap(),
        "leave this alone"
    );
    assert!(store.create(&workspace("CODING")).is_err());
}

#[test]
fn saving_outside_the_store_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let store = SetupStore::new(folder.path().join("setups"));
    let saved = store.create(&workspace("Coding")).unwrap();
    let outside = folder.path().join("outside.toml");
    fs::write(&outside, saved.workspace.to_toml()).unwrap();
    let error = store.save(&outside, &saved.workspace).unwrap_err();
    assert!(error.contains("Refusing"), "{error}");
}

fn desktop() -> FakeDesktop {
    let mut desktop = FakeDesktop {
        monitors: vec![monitor()],
        ..Default::default()
    };
    desktop.add(FakeWindow::new(
        1,
        r"C:\Apps\Code.exe",
        Rect::new(20, 20, 500, 600),
    ));
    desktop.add(FakeWindow::new(
        2,
        r"C:\Apps\WindowsTerminal.exe",
        Rect::new(600, 30, 1100, 700),
    ));
    desktop
}

fn coding() -> Workspace {
    let mut workspace = workspace("Coding");
    workspace.rules = vec![
        Rule {
            exe: "Code.exe".to_owned(),
            class: None,
            title: None,
            last_title: None,
            app_id: None,
            monitor: "m1".to_owned(),
            zone: 0,
        },
        Rule {
            exe: "WindowsTerminal.exe".to_owned(),
            class: None,
            title: None,
            last_title: None,
            app_id: None,
            monitor: "m1".to_owned(),
            zone: 1,
        },
    ];
    workspace
}

#[test]
fn one_click_apply_can_be_undone() {
    let mut desktop = desktop();
    let before: Vec<_> = desktop
        .windows
        .values()
        .map(|window| window.window.frame)
        .collect();
    let mut history = History::default();
    let message = apply_setup(&mut desktop, &mut history, &coding(), &DenyList::default()).unwrap();
    assert!(
        message.contains("2 placed, 0 skipped, 0 failed"),
        "{message}"
    );
    assert!(message.contains("Undo is available"), "{message}");
    assert_eq!(history.len(), 1);
    assert_ne!(desktop.frame_of(1), Some(Rect::new(20, 20, 500, 600)));

    let message = undo_setup(&mut desktop, &mut history, &DenyList::default());
    assert!(
        message.contains("Undo: 2 placed, 0 skipped, 0 failed"),
        "{message}"
    );
    let after: Vec<_> = desktop
        .windows
        .values()
        .map(|window| window.window.frame)
        .collect();
    assert_eq!(after, before);
    assert!(history.is_empty());
    assert_eq!(
        undo_setup(&mut desktop, &mut history, &DenyList::default()),
        "There is nothing to undo."
    );
}

#[test]
fn failed_and_skipped_windows_are_named_in_the_result() {
    let mut desktop = desktop();
    desktop.windows.get_mut(&WindowId(1)).unwrap().refuse = true;
    desktop
        .windows
        .get_mut(&WindowId(2))
        .unwrap()
        .window
        .elevated = true;
    let mut history = History::default();
    let message = apply_setup(&mut desktop, &mut history, &coding(), &DenyList::default()).unwrap();
    assert!(
        message.contains("0 placed, 1 skipped, 1 failed"),
        "{message}"
    );
    assert!(
        message.contains("Code.exe: Windows refused the move (access denied)"),
        "{message}"
    );
    assert!(
        message.contains("WindowsTerminal.exe: skipped (elevated apps cannot be moved"),
        "{message}"
    );
}

#[test]
fn capture_keeps_the_setup_identity_and_current_rules() {
    let mut desktop = desktop();
    desktop.windows.get_mut(&WindowId(1)).unwrap().window.state = WindowState::Maximized;
    let mut previous = coding();
    previous.hotkey = Some("Ctrl+Alt+1".to_owned());
    previous.auto_apply = true;
    let current = std::env::current_exe()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    desktop.add(FakeWindow::new(3, &current, Rect::new(100, 100, 800, 700)));
    let captured = capture_current(&desktop, &previous, &DenyList::default()).unwrap();
    assert_eq!(captured.name, "Coding");
    assert_eq!(captured.hotkey, previous.hotkey);
    assert!(captured.auto_apply);
    assert_eq!(captured.monitors, previous.monitors);
    assert_eq!(captured.rules.len(), 2);
    assert_eq!(captured.rules[1].exe, r"C:\Apps\WindowsTerminal.exe");
    assert!(!captured.rules.iter().any(|rule| rule.exe == current));
}

#[test]
fn a_blank_setup_needs_a_monitor() {
    assert!(blank_workspace("Coding", &[]).is_err());
}
