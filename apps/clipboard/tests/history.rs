use clipboard_history::{
    CaptureOutcome, ClipboardBackend, ClipboardError, ClipboardSnapshot, ExclusionReason, History,
    HistoryConfig, SensitiveKind,
};

fn config() -> HistoryConfig {
    HistoryConfig {
        max_age_seconds: None,
        ..HistoryConfig::default()
    }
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
fn captures_benign_text_and_suppresses_exact_duplicates() {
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
    assert_eq!(history.entries()[0].text, "hello world");
    assert_eq!(history.entries()[0].source_app.as_deref(), Some("editor"));
}

#[test]
fn excludes_empty_and_oversized_text() {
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
    assert!(history.is_empty());
}

#[test]
fn excludes_password_manager_applications_case_insensitively() {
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
    assert!(history.is_empty());
}

#[test]
fn supports_custom_application_exclusions_and_allowing_them() {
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
fn detects_password_manager_export_formats() {
    let cases = [
        "Title,Username,Password,URL,Notes\nExample,user,secret,https://example.test,note",
        "<?xml version=\"1.0\"?><KeyFile><Meta><DatabaseName>Passwords</DatabaseName></Meta><Root></Root></KeyFile>",
        "{\"items\":[{\"login\":{\"username\":\"user\",\"password\":\"secret\"}}]}",
        "***Item***\n{\"fields\":[{\"designation\":\"username\"},{\"designation\":\"password\"}]}",
    ];
    for text in cases {
        let mut history = History::new(config()).unwrap();
        assert_excluded(
            capture(&mut history, text, None, 0),
            ExclusionReason::Sensitive(SensitiveKind::PasswordManagerFormat),
        );
        assert!(history.is_empty());
    }
}

#[test]
fn detects_private_keys_credentials_and_token_like_strings() {
    let cases = [
        (
            "-----BEGIN OPENSSH PRIVATE KEY-----\nabc123\n-----END OPENSSH PRIVATE KEY-----",
            SensitiveKind::PrivateKey,
        ),
        (
            "api_key = \"abc123\"",
            SensitiveKind::CredentialAssignment,
        ),
        (
            "Authorization: Bearer abcdefghijklmnop",
            SensitiveKind::CredentialAssignment,
        ),
        (
            "ghp_abcdefghijklmnopqrstuvwxyzABCDEFGHIJ1234",
            SensitiveKind::TokenLikeString,
        ),
        (
            "AKIAABCDEFGHIJKLMNOP",
            SensitiveKind::TokenLikeString,
        ),
        (
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c",
            SensitiveKind::TokenLikeString,
        ),
        (
            "aB3dE5fG7hJ9kL2mN4pQ6rS8tV1wX0yZ",
            SensitiveKind::TokenLikeString,
        ),
        (
            "0123456789abcdef0123456789abcdef",
            SensitiveKind::TokenLikeString,
        ),
        (
            "a1b2c3d4e5f6g7h8i9j0k1l2m3n4o5p6q7r8s9t0",
            SensitiveKind::TokenLikeString,
        ),
    ];
    for (text, kind) in cases {
        let mut history = History::new(config()).unwrap();
        assert_excluded(
            capture(&mut history, text, None, 0),
            ExclusionReason::Sensitive(kind),
        );
        assert!(history.is_empty());
    }
}

#[test]
fn avoids_filtering_obvious_benign_text() {
    for text in [
        "hello world",
        "password=",
        "{\"password\":\"\"}",
        "123e4567-e89b-12d3-a456-426614174000",
        "The password field should be empty when the form loads.",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    ] {
        let mut history = History::new(config()).unwrap();
        assert!(matches!(
            capture(&mut history, text, None, 0),
            CaptureOutcome::Captured(_)
        ));
    }
}

#[test]
fn sensitive_filter_can_be_disabled_without_disabling_app_exclusions() {
    let mut config = config();
    config.sensitive_filter = false;
    let mut history = History::new(config).unwrap();
    assert_eq!(
        capture(&mut history, "password=hunter2", None, 0),
        CaptureOutcome::Captured(1)
    );
    assert_excluded(
        capture(&mut history, "text", Some("keepassxc"), 1),
        ExclusionReason::ExcludedApplication,
    );
}

#[test]
fn enforces_entry_count_with_newest_entries_first() {
    let mut config = config();
    config.max_entries = 2;
    let mut history = History::new(config).unwrap();
    capture(&mut history, "one", None, 1);
    capture(&mut history, "two", None, 2);
    capture(&mut history, "three", None, 3);
    let ids: Vec<u64> = history.entries().iter().map(|entry| entry.id).collect();
    assert_eq!(ids, [3, 2]);
}

#[test]
fn apply_retention_enforces_limits_on_existing_entries() {
    let mut history = History::new(config()).unwrap();
    capture(&mut history, "one", None, 1);
    capture(&mut history, "two", None, 2);
    capture(&mut history, "three", None, 3);
    let mut value = serde_json::to_value(&history).unwrap();
    value["config"]["max_entries"] = serde_json::Value::from(2);
    let mut history: History = serde_json::from_value(value).unwrap();
    assert_eq!(history.apply_retention(4), 1);
    let ids: Vec<u64> = history.entries().iter().map(|entry| entry.id).collect();
    assert_eq!(ids, [3, 2]);
}

#[test]
fn enforces_total_bytes_by_evicting_oldest_entries() {
    let mut config = config();
    config.max_entry_bytes = 10;
    config.max_total_bytes = 10;
    let mut history = History::new(config).unwrap();
    capture(&mut history, "aaaa", None, 1);
    capture(&mut history, "bbbbbb", None, 2);
    capture(&mut history, "cccccc", None, 3);
    let ids: Vec<u64> = history.entries().iter().map(|entry| entry.id).collect();
    assert_eq!(ids, [3]);
}

#[test]
fn prunes_expired_entries_and_keeps_future_clock_skew_entries() {
    let mut config = config();
    config.max_age_seconds = Some(10);
    let mut history = History::new(config).unwrap();
    capture(&mut history, "future", None, 20_000);
    capture(&mut history, "old", None, 1_000);
    assert_eq!(history.prune_expired(11_000), 0);
    assert_eq!(history.prune_expired(11_001), 1);
    assert_eq!(history.len(), 1);
    assert_eq!(history.entries()[0].text, "future");
    assert_eq!(history.prune_expired(30_001), 1);
    assert!(history.is_empty());
}

#[test]
fn manual_clear_empties_history_without_reusing_identifiers() {
    let mut history = History::new(config()).unwrap();
    capture(&mut history, "one", None, 1);
    capture(&mut history, "two", None, 2);
    assert_eq!(history.clear(), 2);
    assert!(history.is_empty());
    assert_eq!(
        capture(&mut history, "three", None, 3),
        CaptureOutcome::Captured(3)
    );
}

#[test]
fn rejects_invalid_configuration() {
    for mut config in [
        HistoryConfig {
            max_entries: 0,
            ..config()
        },
        HistoryConfig {
            max_entry_bytes: 0,
            ..config()
        },
        HistoryConfig {
            max_total_bytes: 0,
            ..config()
        },
    ] {
        assert!(History::new(config.clone()).is_err());
        config.excluded_apps.insert(String::new());
        assert!(History::new(config).is_err());
    }
}

#[test]
fn debug_output_redacts_clipboard_text() {
    let mut history = History::new(config()).unwrap();
    capture(&mut history, "do-not-print-this", None, 0);
    let output = format!("{history:?}");
    assert!(!output.contains("do-not-print-this"));
}

struct FakeClipboard {
    snapshot: Option<ClipboardSnapshot>,
    written: Option<String>,
}

impl ClipboardBackend for FakeClipboard {
    fn read_text(&mut self) -> Result<Option<ClipboardSnapshot>, ClipboardError> {
        Ok(self.snapshot.take())
    }

    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        self.written = Some(text.to_string());
        Ok(())
    }
}

#[test]
fn clipboard_api_is_behind_a_testable_trait() {
    let mut backend = FakeClipboard {
        snapshot: Some(ClipboardSnapshot {
            text: "from fake clipboard".to_string(),
            source_app: Some("fake-app".to_string()),
        }),
        written: None,
    };
    let snapshot = backend.read_text().unwrap().unwrap();
    let mut history = History::new(config()).unwrap();
    let outcome = history
        .capture(snapshot.text, snapshot.source_app.as_deref(), 1_000)
        .unwrap();
    assert_eq!(outcome, CaptureOutcome::Captured(1));
    backend.write_text(&history.entries()[0].text).unwrap();
    assert_eq!(backend.written.as_deref(), Some("from fake clipboard"));
}
