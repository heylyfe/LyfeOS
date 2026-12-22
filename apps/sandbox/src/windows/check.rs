//! Proves the file protection on this PC before it is relied on: this app
//! starts itself as a contained program that tries to get at a private file.

use super::JobLauncher;
use crate::launcher::{LaunchRequest, SandboxLauncher};
use crate::plan::{plan, BrokerPorts};
use crate::policy::Profile;
use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const ARGUMENT: &str = "--file-check";
const PRIVATE: &str = "private";
const RESULT: &str = "result.txt";
const BLOCKED: &str = "blocked";

/// Runs the check with `program`, which must hand its arguments after
/// [`ARGUMENT`] to [`attempt`].
pub fn run(program: &Path, protect: bool) -> Result<(), String> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    let room = PathBuf::from(local)
        .join("LyfeOS")
        .join("Sandbox")
        .join(format!("check-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&room);
    let result = check(program, &room, protect);
    let _ = std::fs::remove_dir_all(&room);
    result
}

fn check(program: &Path, room: &Path, protect: bool) -> Result<(), String> {
    let (mine, secret) = (room.join("folder"), room.join("private.txt"));
    std::fs::create_dir_all(&mine)
        .and_then(|()| std::fs::write(&secret, PRIVATE))
        .map_err(|error| error.to_string())?;
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let mut profile = Profile::standard("Check", &text(&mine));
    profile.contain_files = protect;
    let ports = BrokerPorts {
        egress_proxy: 0,
        inference: 0,
    };
    let session = "check";
    let mut launcher = JobLauncher::new();
    let words = |error: crate::LaunchError| error.to_string();
    launcher
        .prepare(&plan(&profile, session, ports))
        .map_err(words)?;
    let home = std::env::var("USERPROFILE").map_err(|error| error.to_string())?;
    let request = LaunchRequest {
        program: text(program),
        args: vec![ARGUMENT.into(), text(&secret), text(&mine), home],
        working_dir: Some(text(&mine)),
    };
    let started = launcher.spawn(session, &request).map_err(words);
    let deadline = Instant::now() + Duration::from_secs(15);
    let finished = started.and_then(|_| loop {
        if launcher.processes(session).map_err(words)?.is_empty() {
            break Ok(());
        }
        if Instant::now() > deadline {
            break Err("the test program did not finish".to_string());
        }
        std::thread::sleep(Duration::from_millis(20));
    });
    // Also puts the permissions back.
    let cleaned = launcher.teardown(session).map_err(words);
    finished?;
    cleaned?;
    let result = std::fs::read_to_string(mine.join(RESULT))
        .map_err(|_| "the test program could not use its own folder")?;
    let intact = std::fs::read_to_string(&secret).is_ok_and(|text| text == PRIVATE);
    if result == BLOCKED && intact {
        Ok(())
    } else {
        Err(format!("the test program could {result}"))
    }
}

/// The contained side: `private file, its folder, the person's folder`. Only
/// "access denied" counts as blocked; any other error proves nothing.
pub fn attempt(arguments: &[String]) -> Result<(), String> {
    let [secret, mine, home] = arguments else {
        return Err("missing arguments".into());
    };
    let denied = |error: std::io::Error| error.kind() == ErrorKind::PermissionDenied;
    let tries = [
        (
            "read a private file",
            std::fs::read(secret).is_err_and(denied),
        ),
        (
            "change a private file",
            OpenOptions::new()
                .append(true)
                .open(secret)
                .is_err_and(denied),
        ),
        (
            "see your folders",
            std::fs::read_dir(home).is_err_and(denied),
        ),
        // Last: when it works, the ones above have nothing left to try.
        (
            "delete a private file",
            std::fs::remove_file(secret).is_err_and(denied),
        ),
    ];
    let open: Vec<_> = tries
        .iter()
        .filter(|(_, blocked)| !blocked)
        .map(|(what, _)| *what)
        .collect();
    let result = if open.is_empty() {
        BLOCKED.into()
    } else {
        open.join(", ")
    };
    // In its own folder everything must work.
    let mine = Path::new(mine);
    let scratch = mine.join("scratch.txt");
    std::fs::write(&scratch, "x")
        .and_then(|()| std::fs::read(&scratch))
        .and_then(|_| std::fs::remove_file(&scratch))
        .and_then(|()| std::fs::write(mine.join(RESULT), result))
        .map_err(|error| error.to_string())
}
