use clipboard_history::{
    CaptureOutcome, ClipboardBackend, ClipboardContent, ClipboardError, ClipboardListener,
    ClipboardSnapshot, ExclusionReason, History, HistoryConfig, SensitiveKind,
};

fn config() -> HistoryConfig {
    HistoryConfig {
        max_age_seconds: None,
        ..HistoryConfig::default()
    }
}

#[test]
fn history_config_is_the_shared_clipboard_config_type() {
    let shared = clipboard_config::HistoryConfig::default();
    let app: HistoryConfig = shared.clone();
    assert_eq!(shared, app);
    assert_eq!(
        clipboard_history::normalize_app_name("C:\\Tools\\KeePassXC.EXE"),
        clipboard_config::normalize_app_name("C:\\Tools\\KeePassXC.EXE")
    );
}

fn capture(history: &mut History, text: &str, app: Option<&str>, now: u64) -> CaptureOutcome {
    history
        .capture(text.to_string(), app, now)
        .expect("capture should succeed")
}

fn assert_excluded(outcome: CaptureOutcome, reason: ExclusionReason) {
    assert_eq!(outcome, CaptureOutcome::Excluded(reason));
}

#[test]
fn captures_content_and_suppresses_exact_duplicates() {
    let mut history = History::new(config()).unwrap();
    assert_eq!(
        capture(&mut history, "hello world", Some("editor"), 1_000),
        CaptureOutcome::Captured(1)
    );
    assert_eq!(
        capture(&mut history, "hello world", Some("browser"), 2_000),
        CaptureOutcome::Duplicate(1)
    );
    assert_eq!(history.len(), 1);
    assert_eq!(history.entries()[0].text(), Some("hello world"));

    let image = ClipboardContent::image(1, 1, &[1, 2, 3, 4]).unwrap();
    assert_eq!(
        history.capture_content(image.clone(), None, 3_000).unwrap(),
        CaptureOutcome::Captured(2)
    );
    assert_eq!(
        history.capture_content(image, None, 4_000).unwrap(),
        CaptureOutcome::Duplicate(2)
    );
}

#[test]
fn excludes_empty_oversized_and_invalid_content() {
    let mut config = config();
    config.max_entry_bytes = 4;
    config.max_total_bytes = 20;
    let mut history = History::new(config).unwrap();
    assert_excluded(
        capture(&mut history, " \n\t", None, 0),
        ExclusionReason::Empty,
    );
    assert_excluded(
        capture(&mut history, "ééé", None, 0),
        ExclusionReason::TooLarge { limit: 4 },
    );
    assert!(history
        .capture_content(
            ClipboardContent::files(vec!["relative.txt".to_string()]),
            None,
            0,
        )
        .is_err());
    assert!(history.is_empty());
}

#[test]
fn excludes_sensitive_applications_and_content() {
    let mut history = History::new(config()).unwrap();
    for app in [
        "KeePassXC",
        "C:\\Program Files\\KeePassXC\\KeePassXC.exe",
        "/opt/1Password/1password",
        "BITWARDEN.EXE",
    ] {
        assert_excluded(
            capture(&mut history, "ordinary-looking text", Some(app), 0),
            ExclusionReason::ExcludedApplication,
        );
    }
    let cases = [
        (
            "Title,Username,Password,URL\na,b,c,d",
            SensitiveKind::PasswordManagerFormat,
        ),
        (
            "-----BEGIN OPENSSH PRIVATE KEY-----\nabc123",
            SensitiveKind::PrivateKey,
        ),
        ("api_key = \"abc123\"", SensitiveKind::CredentialAssignment),
        (
            "ghp_abcdefghijklmnopqrstuvwxyzABCDEFGHIJ1234",
            SensitiveKind::TokenLikeString,
        ),
        (
            "0123456789abcdef0123456789abcdef",
            SensitiveKind::TokenLikeString,
        ),
    ];
    for (text, kind) in cases {
        assert_excluded(
            capture(&mut history, text, None, 0),
            ExclusionReason::Sensitive(kind),
        );
    }
    assert!(history.is_empty());
}

#[test]
fn custom_application_exclusions_can_be_changed() {
    let mut history = History::new(config()).unwrap();
    history.exclude_app("C:\\Tools\\PrivateNotes.exe").unwrap();
    assert_excluded(
        capture(&mut history, "note", Some("privatenotes"), 0),
        ExclusionReason::ExcludedApplication,
    );
    assert!(history.allow_app("PRIVATENOTES.EXE"));
    assert_eq!(
        capture(&mut history, "note", Some("privatenotes"), 0),
        CaptureOutcome::Captured(1)
    );
}

#[test]
fn retention_evicts_oldest_and_applies_to_existing_entries() {
    let mut config = config();
    config.max_entries = 2;
    config.max_total_bytes = 10;
    let mut history = History::new(config).unwrap();
    capture(&mut history, "aaaa", None, 1);
    capture(&mut history, "bbbbbb", None, 2);
    assert_eq!(history.len(), 2);
    capture(&mut history, "cc", None, 3);
    capture(&mut history, "dd", None, 4);
    let ids: Vec<u64> = history.entries().iter().map(|entry| entry.id).collect();
    assert_eq!(ids, [4, 3]);

    let mut value = serde_json::to_value(&history).unwrap();
    value["config"]["max_entries"] = serde_json::Value::from(1);
    let mut history: History = serde_json::from_value(value).unwrap();
    assert_eq!(history.apply_retention(5), 1);
    assert_eq!(history.len(), 1);
}

#[test]
fn expiry_and_manual_clear_do_not_reuse_ids() {
    let mut config = config();
    config.max_age_seconds = Some(10);
    let mut history = History::new(config).unwrap();
    capture(&mut history, "future", None, 20_000);
    capture(&mut history, "old", None, 1_000);
    assert_eq!(history.prune_expired(11_000), 0);
    assert_eq!(history.prune_expired(11_001), 1);
    assert_eq!(history.clear(), 1);
    assert_eq!(
        capture(&mut history, "new", None, 30_002),
        CaptureOutcome::Captured(3)
    );
}

#[test]
fn search_covers_text_rich_text_and_file_paths() {
    let mut history = History::new(config()).unwrap();
    history
        .capture_content(
            ClipboardContent::rich_text("fallback".to_string(), b"{\\rtf1\\ansi body}").unwrap(),
            None,
            1,
        )
        .unwrap();
    history
        .capture_content(
            ClipboardContent::files(vec!["C:\\Users\\me\\address.txt".to_string()]),
            None,
            2,
        )
        .unwrap();
    capture(&mut history, "plain needle", None, 3);
    assert_eq!(history.search("FALLBACK"), vec![1]);
    assert_eq!(history.search("address"), vec![2]);
    assert_eq!(history.search("needle"), vec![3]);
}

#[test]
fn legacy_text_json_remains_readable_and_debug_is_redacted() {
    let legacy = r#"{
        "format_version": 1,
        "entries": [{"id": 1, "text": "legacy secret", "source_app": null, "captured_at_unix_ms": 1}],
        "next_id": 2,
        "config": {}
    }"#;
    let history: History = serde_json::from_str(legacy).unwrap();
    history.validate().unwrap();
    assert_eq!(history.entries()[0].text(), Some("legacy secret"));
    assert!(!format!("{history:?}").contains("legacy secret"));
}

struct FakeClipboard {
    snapshot: Option<ClipboardSnapshot>,
    written: Option<ClipboardContent>,
}

impl ClipboardBackend for FakeClipboard {
    fn read(&mut self) -> Result<Option<ClipboardSnapshot>, ClipboardError> {
        Ok(self.snapshot.take())
    }

    fn write(&mut self, content: &ClipboardContent) -> Result<(), ClipboardError> {
        self.written = Some(content.clone());
        Ok(())
    }
}

struct FakeListener {
    running: bool,
    changed: bool,
}

impl ClipboardListener for FakeListener {
    fn start(&mut self) -> Result<(), ClipboardError> {
        self.running = true;
        Ok(())
    }

    fn stop(&mut self) -> Result<(), ClipboardError> {
        self.running = false;
        Ok(())
    }

    fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    fn is_running(&self) -> bool {
        self.running
    }
}

#[test]
fn clipboard_and_listener_are_testable_behind_traits() {
    let mut backend = FakeClipboard {
        snapshot: Some(ClipboardSnapshot {
            content: ClipboardContent::text("from fake clipboard".to_string()),
            source_app: Some("fake-app".to_string()),
        }),
        written: None,
    };
    let snapshot = backend.read().unwrap().unwrap();
    let mut history = History::new(config()).unwrap();
    let outcome = history
        .capture_content(snapshot.content, snapshot.source_app.as_deref(), 1_000)
        .unwrap();
    assert_eq!(outcome, CaptureOutcome::Captured(1));
    backend.write(&history.entries()[0].content).unwrap();
    assert_eq!(backend.written.unwrap().summary(30), "from fake clipboard");

    let mut listener = FakeListener {
        running: false,
        changed: true,
    };
    assert!(!listener.is_running());
    listener.start().unwrap();
    assert!(listener.is_running());
    assert!(listener.take_changed());
    assert!(!listener.take_changed());
    listener.stop().unwrap();
    assert!(!listener.is_running());
}

#[test]
fn a_copy_from_word_is_kept_and_its_formatting_is_not_searched() {
    let rtf = br"{\rtf1\ansi\ansicpg1252\deff0\nouicompat\deflang1033{\fonttbl{\f0\fnil\fcharset0 Calibri;}}
{\*\themedata 504b030414000600080000002100e9de0fbfff0000001c020000130000005b436f6e74656e745f54797065735d2e786d6c}
\viewkind4\uc1\pard\sa200\sl276\slmult1\f0\fs22 Caf\'e9 menu\par
}";
    let word = ClipboardContent::rich_text("Café menu".to_string(), rtf).unwrap();
    let mut history = History::new(config()).unwrap();
    assert_eq!(
        history.capture_content(word, None, 1).unwrap(),
        CaptureOutcome::Captured(1)
    );
    assert_eq!(history.search("menu"), vec![1]);
    assert!(history.search("fonttbl").is_empty());
    assert!(history.search("calibri").is_empty());

    let hidden = br"{\rtf1\ansi {\b pass}word: hunter2\par}";
    let hidden = ClipboardContent::rich_text("harmless".to_string(), hidden).unwrap();
    assert_excluded(
        history.capture_content(hidden, None, 2).unwrap(),
        ExclusionReason::Sensitive(SensitiveKind::CredentialAssignment),
    );
}

#[test]
fn copying_something_again_brings_it_to_the_top() {
    let mut config = config();
    config.max_age_seconds = Some(10);
    let mut history = History::new(config).unwrap();
    capture(&mut history, "first", None, 0);
    capture(&mut history, "second", None, 1_000);
    assert_eq!(
        capture(&mut history, "first", None, 9_000),
        CaptureOutcome::Duplicate(1)
    );
    assert_eq!(history.entries()[0].text(), Some("first"));
    history.prune_expired(12_000);
    assert_eq!(history.entries().len(), 1);
}

#[test]
fn removing_one_entry_keeps_the_rest() {
    let mut history = History::default();
    history.capture("first".into(), None, 1).unwrap();
    history.capture("second".into(), None, 2).unwrap();
    let ids = history.search("");
    assert!(history.remove(ids[0]));
    assert!(!history.remove(ids[0]));
    assert_eq!(history.search(""), ids[1..]);
}
