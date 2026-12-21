mod common;

use screenshot::{
    Annotation, CaptureError, ClipboardError, CommitOutcome, FakeCapture, FakeClipboard, Point,
    RetryPolicy, ScreenshotConfig, ScreenshotSession, SelectionError, SelectionMode,
    SelectionState, SessionError,
};
use std::time::Duration;

fn make_session(config: ScreenshotConfig) -> ScreenshotSession<FakeCapture, FakeClipboard> {
    ScreenshotSession::new(
        FakeCapture::new(common::desktop()),
        FakeClipboard::default(),
        config,
    )
}

fn no_sleep(_: Duration) {}

#[test]
fn release_puts_dib_on_clipboard_before_lazy_png() {
    let mut session = make_session(ScreenshotConfig::default());
    session.begin(Point::new(10, 10)).unwrap();
    session.drag(Point::new(20, 30)).unwrap();
    let outcome = session.commit_at_with(0, &mut no_sleep).unwrap();
    let CommitOutcome::Copied(copied) = outcome else {
        panic!("expected a copied image");
    };
    assert_eq!(copied.clipboard_attempts, 1);
    assert_eq!(
        (
            copied.payload.frame().width(),
            copied.payload.frame().height()
        ),
        (10, 20)
    );
    assert!(copied.saved_path.is_none());
    assert!(copied.save_error.is_none());

    let clipboard = session.clipboard_backend_mut();
    assert_eq!(clipboard.writes.len(), 1);
    assert!(clipboard.writes[0].deferred_png);
    assert_eq!(clipboard.writes[0].png_bytes, None);
    assert!(clipboard.writes[0].dib_bytes > 40);
    assert!(clipboard.writes[0].dibv5_bytes > 124);
    let png_bytes = clipboard.render_delayed_png().unwrap();
    assert!(png_bytes > 8);
    assert_eq!(clipboard.writes[0].png_bytes, Some(png_bytes));
}

#[test]
fn locked_clipboard_retries_with_bounded_backoff() {
    let mut session = make_session(ScreenshotConfig::default());
    session
        .clipboard_backend_mut()
        .fail_next(ClipboardError::Locked);
    session
        .clipboard_backend_mut()
        .fail_next(ClipboardError::Locked);
    session.begin(Point::new(0, 0)).unwrap();
    session.drag(Point::new(10, 10)).unwrap();
    let mut delays = Vec::new();
    let outcome = session
        .commit_at_with(0, &mut |delay| delays.push(delay))
        .unwrap();
    let CommitOutcome::Copied(copied) = outcome else {
        panic!("expected a copied image");
    };
    assert_eq!(copied.clipboard_attempts, 3);
    assert_eq!(
        delays,
        vec![Duration::from_millis(5), Duration::from_millis(10)]
    );
}

#[test]
fn locked_clipboard_eventually_returns_a_clear_error() {
    let mut session = make_session(ScreenshotConfig::default());
    for _ in 0..4 {
        session
            .clipboard_backend_mut()
            .fail_next(ClipboardError::Locked);
    }
    session.begin(Point::new(0, 0)).unwrap();
    session.drag(Point::new(10, 10)).unwrap();
    let mut delays = Vec::new();
    let error = session
        .commit_at_with(0, &mut |delay| delays.push(delay))
        .unwrap_err();
    assert!(matches!(
        error,
        SessionError::Clipboard(ClipboardError::Locked)
    ));
    assert_eq!(delays.len(), 3);
    assert!(session.clipboard_backend().writes.is_empty());
    assert_eq!(session.selection().state(), &SelectionState::Idle);
    assert!(error.to_string().contains("locked by another app"));
}

#[test]
fn non_retryable_clipboard_failure_does_not_sleep() {
    let mut session = make_session(ScreenshotConfig::default());
    session
        .clipboard_backend_mut()
        .fail_next(ClipboardError::Os("denied".to_owned()));
    session.begin(Point::new(0, 0)).unwrap();
    session.drag(Point::new(10, 10)).unwrap();
    let mut slept = false;
    let error = session
        .commit_at_with(0, &mut |_| slept = true)
        .unwrap_err();
    assert!(matches!(
        error,
        SessionError::Clipboard(ClipboardError::Os(_))
    ));
    assert!(!slept);
}

#[test]
fn capture_failure_and_monitor_unplug_are_injectable() {
    let mut session = make_session(ScreenshotConfig::default());
    session
        .capture_backend_mut()
        .fail_next(CaptureError::Failed("injected".to_owned()));
    assert!(matches!(
        session.begin(Point::new(0, 0)),
        Err(SessionError::Capture(_))
    ));
    assert_eq!(session.capture_backend().capture_count, 0);

    session.begin(Point::new(0, 0)).unwrap();
    session.drag(Point::new(10, 10)).unwrap();
    session.capture_backend_mut().current_monitors.pop();
    assert!(matches!(
        session.commit_at_with(0, &mut no_sleep),
        Err(SessionError::TopologyChanged)
    ));
    assert!(session.clipboard_backend().writes.is_empty());
}

#[test]
fn zero_size_selection_does_not_touch_clipboard() {
    let mut session = make_session(ScreenshotConfig::default());
    session.begin(Point::new(10, 10)).unwrap();
    assert!(matches!(
        session.commit_at_with(0, &mut no_sleep),
        Err(SessionError::Selection(SelectionError::EmptySelection))
    ));
    assert!(session.clipboard_backend().writes.is_empty());
    session.drag(Point::new(20, 20)).unwrap();
    assert!(session.commit_at_with(0, &mut no_sleep).is_ok());
}

#[test]
fn monitor_and_active_window_modes_crop_with_negative_origins() {
    let mut session = make_session(ScreenshotConfig::default());
    session.begin(Point::new(-10, 0)).unwrap();
    session.choose(SelectionMode::Monitor(0)).unwrap();
    let CommitOutcome::Copied(copied) = session.commit_at_with(0, &mut no_sleep).unwrap() else {
        panic!("expected a copied image");
    };
    assert_eq!(
        (
            copied.payload.frame().width(),
            copied.payload.frame().height()
        ),
        (200, 200)
    );

    let mut session = make_session(ScreenshotConfig::default());
    session.begin(Point::new(0, 0)).unwrap();
    session.choose(SelectionMode::ActiveWindow).unwrap();
    let CommitOutcome::Copied(copied) = session.commit_at_with(0, &mut no_sleep).unwrap() else {
        panic!("expected a copied image");
    };
    assert_eq!(
        (
            copied.payload.frame().width(),
            copied.payload.frame().height()
        ),
        (200, 130)
    );
}

#[test]
fn auto_save_runs_after_copy_and_save_failure_does_not_undo_it() {
    let directory = common::TempDir::new();
    let config = ScreenshotConfig {
        auto_save: true,
        save_folder: directory.string(),
        ..Default::default()
    };
    let mut session = make_session(config);
    session.begin(Point::new(0, 0)).unwrap();
    session.drag(Point::new(10, 10)).unwrap();
    let CommitOutcome::Copied(copied) = session.commit_at_with(0, &mut no_sleep).unwrap() else {
        panic!("expected a copied image");
    };
    let path = copied.saved_path.unwrap();
    assert_eq!(&std::fs::read(path).unwrap()[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(session.clipboard_backend().writes.len(), 1);

    let blocked = directory.path().join("blocked");
    std::fs::write(&blocked, b"not a directory").unwrap();
    let config = ScreenshotConfig {
        auto_save: true,
        save_folder: blocked.to_string_lossy().into_owned(),
        ..Default::default()
    };
    let mut session = make_session(config);
    session.begin(Point::new(0, 0)).unwrap();
    session.drag(Point::new(10, 10)).unwrap();
    let CommitOutcome::Copied(copied) = session.commit_at_with(0, &mut no_sleep).unwrap() else {
        panic!("expected a copied image");
    };
    assert!(copied.save_error.is_some());
    assert_eq!(session.clipboard_backend().writes.len(), 1);
}

#[test]
fn annotation_is_opt_in_and_finishes_through_the_same_copy_path() {
    let config = ScreenshotConfig {
        annotate: true,
        ..Default::default()
    };
    let mut session = make_session(config.clone());
    session.begin(Point::new(0, 0)).unwrap();
    session.drag(Point::new(20, 20)).unwrap();
    let CommitOutcome::Annotate(mut document) = session.commit_at_with(0, &mut no_sleep).unwrap()
    else {
        panic!("expected annotation");
    };
    assert!(session.clipboard_backend().writes.is_empty());
    let original = document.frame().to_rgba();
    document
        .add(Annotation::Pen(vec![
            Point::new(1, 1),
            Point::new(5, 5),
            Point::new(8, 2),
        ]))
        .unwrap();
    let payload = document.into_payload().unwrap();
    assert_ne!(payload.frame().to_rgba(), original);
    let copied = screenshot::complete_copy(
        session.clipboard_backend_mut(),
        &payload,
        &config,
        RetryPolicy::default(),
        0,
        &mut no_sleep,
    )
    .unwrap();
    assert_eq!(copied.clipboard_attempts, 1);
    assert_eq!(session.clipboard_backend().writes.len(), 1);
}

#[test]
fn vault_commit_returns_the_cropped_frame_without_touching_the_clipboard() {
    let mut session = make_session(ScreenshotConfig::default());
    session.begin(Point::new(10, 10)).unwrap();
    session.drag(Point::new(20, 30)).unwrap();
    let CommitOutcome::Vault(frame) = session.commit_vault().unwrap() else {
        panic!("expected a vault frame");
    };
    assert_eq!((frame.width(), frame.height()), (10, 20));
    assert!(session.clipboard_backend().writes.is_empty());
    assert!(session.clipboard_backend().texts.is_empty());
    assert_eq!(session.selection().state(), &SelectionState::Idle);
}

#[test]
fn ocr_commit_returns_the_cropped_frame_without_touching_the_clipboard() {
    let mut session = make_session(ScreenshotConfig::default());
    session.begin(Point::new(10, 10)).unwrap();
    session.drag(Point::new(20, 30)).unwrap();
    let CommitOutcome::Ocr(frame) = session.commit_ocr().unwrap() else {
        panic!("expected an OCR frame");
    };
    assert_eq!((frame.width(), frame.height()), (10, 20));
    assert!(session.clipboard_backend().writes.is_empty());
    assert!(session.clipboard_backend().texts.is_empty());
    assert_eq!(session.selection().state(), &SelectionState::Idle);
}
