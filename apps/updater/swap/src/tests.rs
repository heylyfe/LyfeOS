use std::collections::VecDeque;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::backend::{ReplaceApi, Sleeper, SwapErrorKind, SwapOperation, WindowsSwap};

const ERROR_FILE_NOT_FOUND: i32 = 2;
const ERROR_ACCESS_DENIED: i32 = 5;
const ERROR_SHARING_VIOLATION: i32 = 32;
const ERROR_LOCK_VIOLATION: i32 = 33;
const ERROR_ALREADY_EXISTS: i32 = 183;

#[derive(Default)]
struct FakeState {
    replace_results: VecDeque<io::Result<()>>,
    move_results: VecDeque<io::Result<()>>,
    replace_calls: usize,
    move_calls: usize,
    write_through: Vec<bool>,
}

#[derive(Clone, Default)]
struct FakeApi {
    state: Arc<Mutex<FakeState>>,
}

impl FakeApi {
    fn new(replace_results: Vec<io::Result<()>>, move_results: Vec<io::Result<()>>) -> Self {
        let api = Self::default();
        {
            let mut state = api.state.lock().unwrap();
            state.replace_results = replace_results.into();
            state.move_results = move_results.into();
        }
        api
    }

    fn calls(&self) -> (usize, usize) {
        let state = self.state.lock().unwrap();
        (state.replace_calls, state.move_calls)
    }

    fn assert_write_through(&self) {
        let state = self.state.lock().unwrap();
        assert!(!state.write_through.is_empty());
        assert!(state.write_through.iter().all(|value| *value));
    }
}

impl ReplaceApi for FakeApi {
    fn replace_file(
        &self,
        _target: &Path,
        _replacement: &Path,
        write_through: bool,
    ) -> io::Result<()> {
        let mut state = self.state.lock().unwrap();
        state.replace_calls += 1;
        state.write_through.push(write_through);
        state
            .replace_results
            .pop_front()
            .expect("missing fake ReplaceFileW result")
    }

    fn move_file(
        &self,
        _replacement: &Path,
        _target: &Path,
        write_through: bool,
    ) -> io::Result<()> {
        let mut state = self.state.lock().unwrap();
        state.move_calls += 1;
        state.write_through.push(write_through);
        state
            .move_results
            .pop_front()
            .expect("missing fake MoveFileExW result")
    }
}

#[derive(Clone, Default)]
struct FakeSleeper {
    delays: Arc<Mutex<Vec<Duration>>>,
}

impl FakeSleeper {
    fn delays(&self) -> Vec<Duration> {
        self.delays.lock().unwrap().clone()
    }
}

impl Sleeper for FakeSleeper {
    fn sleep(&self, duration: Duration) {
        self.delays.lock().unwrap().push(duration);
    }
}

#[test]
fn sharing_violation_retries_with_bounded_backoff() {
    let api = FakeApi::new(
        vec![
            windows_error(ERROR_SHARING_VIOLATION),
            windows_error(ERROR_SHARING_VIOLATION),
            Ok(()),
        ],
        vec![],
    );
    let sleeper = FakeSleeper::default();
    let swap = WindowsSwap::with_backend(api.clone(), sleeper.clone());

    swap.replace(Path::new("next.json"), Path::new("current.json"))
        .unwrap();

    assert_eq!(api.calls(), (3, 0));
    assert_eq!(
        sleeper.delays(),
        vec![Duration::from_millis(50), Duration::from_millis(100)]
    );
    api.assert_write_through();
}

#[test]
fn persistent_sharing_violation_returns_a_classified_error() {
    let api = FakeApi::new(
        vec![
            windows_error(ERROR_SHARING_VIOLATION),
            windows_error(ERROR_SHARING_VIOLATION),
            windows_error(ERROR_SHARING_VIOLATION),
        ],
        vec![],
    );
    let sleeper = FakeSleeper::default();
    let swap = WindowsSwap::with_backend(api.clone(), sleeper.clone());

    let error = swap
        .replace(Path::new("next.json"), Path::new("current.json"))
        .unwrap_err();

    assert_eq!(error.kind, SwapErrorKind::SharingViolation);
    assert_eq!(error.operation, SwapOperation::ReplaceFile);
    assert_eq!(error.attempts, 3);
    assert_eq!(api.calls(), (3, 0));
    assert_eq!(sleeper.delays().len(), 2);
}

#[test]
fn antivirus_lock_is_retried_without_changing_security_settings() {
    let api = FakeApi::new(vec![windows_error(ERROR_LOCK_VIOLATION), Ok(())], vec![]);
    let sleeper = FakeSleeper::default();
    let swap = WindowsSwap::with_backend(api.clone(), sleeper.clone());

    swap.replace(Path::new("next.json"), Path::new("current.json"))
        .unwrap();

    assert_eq!(api.calls(), (2, 0));
    assert_eq!(sleeper.delays(), vec![Duration::from_millis(50)]);
    api.assert_write_through();
}

#[test]
fn persistent_antivirus_lock_is_not_retried_forever() {
    let api = FakeApi::new(
        vec![
            windows_error(ERROR_LOCK_VIOLATION),
            windows_error(ERROR_LOCK_VIOLATION),
            windows_error(ERROR_LOCK_VIOLATION),
        ],
        vec![],
    );
    let sleeper = FakeSleeper::default();
    let swap = WindowsSwap::with_backend(api.clone(), sleeper.clone());

    let error = swap
        .replace(Path::new("next.json"), Path::new("current.json"))
        .unwrap_err();

    assert_eq!(error.kind, SwapErrorKind::LockViolation);
    assert_eq!(error.operation, SwapOperation::ReplaceFile);
    assert_eq!(error.attempts, 3);
    assert!(error.to_string().contains("possible antivirus or indexer"));
    assert_eq!(api.calls(), (3, 0));
    assert_eq!(sleeper.delays().len(), 2);
}

#[test]
fn missing_target_uses_move_file_with_write_through() {
    let api = FakeApi::new(vec![windows_error(ERROR_FILE_NOT_FOUND)], vec![Ok(())]);
    let sleeper = FakeSleeper::default();
    let swap = WindowsSwap::with_backend(api.clone(), sleeper.clone());

    swap.replace(Path::new("next.json"), Path::new("current.json"))
        .unwrap();

    assert_eq!(api.calls(), (1, 1));
    assert!(sleeper.delays().is_empty());
    api.assert_write_through();
}

#[test]
fn target_creation_race_retries_replace_instead_of_overwriting() {
    let api = FakeApi::new(
        vec![windows_error(ERROR_FILE_NOT_FOUND), Ok(())],
        vec![windows_error(ERROR_ALREADY_EXISTS)],
    );
    let sleeper = FakeSleeper::default();
    let swap = WindowsSwap::with_backend(api.clone(), sleeper.clone());

    swap.replace(Path::new("next.json"), Path::new("current.json"))
        .unwrap();

    assert_eq!(api.calls(), (2, 1));
    assert_eq!(sleeper.delays(), vec![Duration::from_millis(50)]);
    api.assert_write_through();
}

#[test]
fn access_denied_is_not_retried_or_bypassed() {
    let api = FakeApi::new(vec![windows_error(ERROR_ACCESS_DENIED)], vec![]);
    let sleeper = FakeSleeper::default();
    let swap = WindowsSwap::with_backend(api.clone(), sleeper.clone());

    let error = swap
        .replace(Path::new("next.json"), Path::new("current.json"))
        .unwrap_err();

    assert_eq!(error.kind, SwapErrorKind::AccessDenied);
    assert_eq!(error.attempts, 1);
    assert_eq!(api.calls(), (1, 0));
    assert!(sleeper.delays().is_empty());
}

#[test]
fn invalid_paths_are_rejected_before_any_win32_call() {
    let cases = [
        (Path::new("next\0.json"), Path::new("current.json")),
        (Path::new("next.json"), Path::new("current\0.json")),
        (Path::new(""), Path::new("current.json")),
    ];

    for (replacement, target) in cases {
        let api = FakeApi::default();
        let sleeper = FakeSleeper::default();
        let swap = WindowsSwap::with_backend(api.clone(), sleeper.clone());

        let error = swap.replace(replacement, target).unwrap_err();

        assert_eq!(error.kind, SwapErrorKind::InvalidPath);
        assert_eq!(error.operation, SwapOperation::Validate);
        assert_eq!(error.attempts, 0);
        assert_eq!(api.calls(), (0, 0));
        assert!(sleeper.delays().is_empty());
    }
}

fn windows_error(code: i32) -> io::Result<()> {
    Err(io::Error::from_raw_os_error(code))
}
