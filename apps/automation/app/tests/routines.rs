use automation_app::{outcomes, Routine, Task};
use automation_macros::{load, save};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The real worker, built from the core's own crate.
fn worker() -> PathBuf {
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let built = Command::new(env!("CARGO"))
        .args([
            "build",
            "--locked",
            "--bin",
            "automation-worker",
            "--target-dir",
        ])
        .arg(core.join("target"))
        .arg("--manifest-path")
        .arg(core.join("Cargo.toml"))
        .status()
        .unwrap();
    assert!(built.success());
    let name = format!("automation-worker{}", std::env::consts::EXE_SUFFIX);
    core.join("target/debug").join(name)
}

#[test]
fn a_saved_routine_runs_only_after_its_dry_run() {
    let home = std::env::temp_dir().join(format!("automation-app-{}", std::process::id()));
    fs::create_dir_all(&home).unwrap();
    let at = |name: &str| home.join(name);
    let text = |name: &str| at(name).to_str().unwrap().to_owned();
    fs::create_dir(at("Backup")).unwrap();
    fs::create_dir(at("Done")).unwrap();
    fs::write(at("a.txt"), "one").unwrap();
    fs::write(at("b.txt"), "two").unwrap();

    let mut routine = Routine::new("Tidy up".into());
    routine.tasks = vec![
        Task::Copy {
            file: text("a.txt"),
            folder: text("Backup"),
        },
        Task::Move {
            file: text("b.txt"),
            folder: text("Done"),
        },
    ];
    assert_eq!(routine.tasks[0].text(), "Copy a.txt to Backup");
    let folder = at("routines");
    save(&folder.join("1.json"), &routine).unwrap();
    let (saved, problems) = load::<Routine>(&folder);
    assert!(problems.is_empty());
    assert_eq!(saved[0].item, routine);

    let (worker, history) = (worker(), at("history.txt"));
    let prepared = routine.prepare(&worker, &history).unwrap();
    assert_eq!(prepared.lines.len(), 2);
    assert!(at("b.txt").exists() && !at("Backup/a.txt").exists());

    let report = prepared.approve_and_run().unwrap().wait();
    assert_eq!(outcomes(&report), [Some(Ok(())), Some(Ok(()))]);
    assert_eq!(fs::read_to_string(at("Backup/a.txt")).unwrap(), "one");
    assert!(!at("b.txt").exists() && at("Done/b.txt").exists());
    let history_text = fs::read_to_string(&history).unwrap();
    assert!(history_text.contains("PlanApproved") && history_text.contains("RunSucceeded"));

    // Nothing is overwritten, and the reason names the step.
    let again = routine.prepare(&worker, &history).err().unwrap();
    assert!(again.starts_with("Step 1, Copy a.txt to Backup"), "{again}");
    assert!(Routine::new("Empty".into())
        .prepare(&worker, &history)
        .is_err());

    // Stop blocks a run that has not started yet.
    routine.tasks.remove(1);
    fs::remove_file(at("Backup/a.txt")).unwrap();
    let prepared = routine.prepare(&worker, &history).unwrap();
    prepared.stop();
    assert!(prepared.approve_and_run().is_err());
    assert!(!at("Backup/a.txt").exists());
    fs::remove_dir_all(home).unwrap();
}
