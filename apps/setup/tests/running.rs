//! Copies of this test program stand in for apps.
#![cfg(windows)]

use setup::{ChangeOver, Running};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, PostQuitMessage,
    RegisterClassW, MSG, WM_CLOSE, WM_DESTROY, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_POPUP,
    WS_VISIBLE,
};

const SOON: Duration = Duration::from_secs(1);
const LONG: Duration = Duration::from_secs(20);

unsafe extern "system" fn plain(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_DESTROY {
        PostQuitMessage(0);
    }
    DefWindowProcW(window, message, w, l)
}

unsafe extern "system" fn stubborn(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_CLOSE {
        return LRESULT(0);
    }
    DefWindowProcW(window, message, w, l)
}

/// Not a test of its own: this is the app.
#[test]
fn app() {
    let Ok(kind) = std::env::var("SETUP_TEST_APP") else {
        return;
    };
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(if kind == "stubborn" { stubborn } else { plain }),
            lpszClassName: match kind.as_str() {
                "foreign" => w!("SomethingHidden"),
                _ => w!("LyfeOS.Test.Window"),
            },
            ..Default::default()
        };
        RegisterClassW(&class);
        let style = match kind.as_str() {
            "hidden" | "foreign" | "owned" => WS_OVERLAPPEDWINDOW,
            _ => WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        };
        let owner = (kind == "owned").then(|| {
            CreateWindowExW(
                Default::default(),
                w!("Static"),
                None,
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )
            .unwrap()
        });
        let (name, title) = (class.lpszClassName, PCWSTR(w!("Test").0));
        let window = CreateWindowExW(
            Default::default(),
            name,
            title,
            style,
            0,
            0,
            200,
            100,
            owner,
            None,
            None,
            None,
        )
        .unwrap();
        if kind == "asks" {
            let _ = EnableWindow(window, false);
        }
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
    }
}

/// Ends the app when the test is over, also when it failed.
struct App(Child);

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(root: &Path, release: &str, kind: &str) -> App {
    let exe: PathBuf = root.join("releases").join(release).join("payload\\app.exe");
    std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
    std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
    let app = Command::new(exe)
        .args(["app", "--exact"])
        .env("SETUP_TEST_APP", kind)
        .spawn();
    App(app.unwrap())
}

fn wait_for(root: &Path) -> Running {
    let start = Instant::now();
    loop {
        if let Some(running) = Running::find(root) {
            return running;
        }
        assert!(start.elapsed() < LONG, "the app did not show up");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn an_app_is_found_by_its_folder_and_closed() {
    let folder = tempfile::tempdir().unwrap();
    let (notes, notes_two) = (folder.path().join("mail"), folder.path().join("mail-two"));
    let mut two = start(&notes_two, "a", "visible");
    wait_for(&notes_two);
    // A longer name is another app.
    assert!(Running::find(&notes).is_none());

    // The old version is still open next to a new one, and one is only in the tray.
    let (mut one, mut tray) = (start(&notes, "a", "visible"), start(&notes, "b", "hidden"));
    let start = Instant::now();
    while wait_for(&notes).count() < 2 {
        assert!(start.elapsed() < LONG);
    }
    assert!(wait_for(&notes).close(LONG));
    assert!(one.0.try_wait().unwrap().unwrap().success());
    assert!(tray.0.try_wait().unwrap().unwrap().success());
    assert!(Running::find(&notes).is_none());
    assert!(two.0.try_wait().unwrap().is_none());
}

/// Launcher is like this.
#[test]
fn a_hidden_main_window_behind_another_one_is_closed() {
    let folder = tempfile::tempdir().unwrap();
    let mut app = start(folder.path(), "a", "owned");
    assert!(wait_for(folder.path()).close(LONG));
    assert!(app.0.try_wait().unwrap().unwrap().success());
}

#[test]
fn an_app_that_does_not_want_to_close_stays() {
    let folder = tempfile::tempdir().unwrap();
    for kind in ["stubborn", "asks"] {
        let root = folder.path().join(kind);
        let mut app = start(&root, "a", kind);
        assert!(!wait_for(&root).close(SOON), "{kind}");
        assert!(app.0.try_wait().unwrap().is_none(), "{kind}");
    }
}

#[test]
fn a_program_without_a_window_of_ours_is_not_an_open_app() {
    let folder = tempfile::tempdir().unwrap();
    let _app = start(folder.path(), "a", "foreign");
    std::thread::sleep(SOON);
    assert!(Running::find(folder.path()).is_none());
}

#[test]
fn an_open_app_closes_and_opens_again() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().join("mail");
    assert_eq!(setup::change_over(&root), ChangeOver::NotOpen);
    let mut old = start(&root, "a", "visible");
    wait_for(&root);
    // Where Setup puts the launcher of each app. This one only has to start.
    let comspec = std::env::var_os("COMSPEC").unwrap();
    std::fs::copy(comspec, root.join("launch.exe")).unwrap();
    assert_eq!(setup::change_over(&root), ChangeOver::OpenAgain);
    assert!(old.0.try_wait().unwrap().unwrap().success());

    let root = folder.path().join("without-launcher");
    let mut old = start(&root, "a", "visible");
    wait_for(&root);
    assert_eq!(setup::change_over(&root), ChangeOver::Closed);
    assert!(old.0.try_wait().unwrap().is_some());
}

#[test]
fn an_app_that_would_lose_something_is_left_open() {
    let folder = tempfile::tempdir().unwrap();
    // Search hides instead of closing, and its hidden window has another name.
    for (id, kind) in [("notes", "visible"), ("search", "foreign")] {
        let root = folder.path().join(id);
        let mut app = start(&root, "a", kind);
        assert!(wait_for(&root).stays(), "{id}");
        assert_eq!(setup::change_over(&root), ChangeOver::StillOpen, "{id}");
        std::thread::sleep(SOON);
        assert!(app.0.try_wait().unwrap().is_none(), "{id}");
    }
}

#[test]
fn an_app_that_cannot_open_is_an_error() {
    let folder = tempfile::tempdir().unwrap();
    assert!(setup::reopen(folder.path()).is_err());
}
