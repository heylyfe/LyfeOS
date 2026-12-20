use clipboard_history::{CaptureOutcome, History, HistoryConfig, Storage, StorageError};
use std::fs;

const PASSPHRASE: &str = "correct horse battery staple";

fn history_with_text(text: &str) -> History {
    let mut history = History::new(HistoryConfig {
        max_age_seconds: None,
        ..HistoryConfig::default()
    })
    .unwrap();
    assert_eq!(
        history
            .capture(text.to_string(), Some("test"), 1_000)
            .unwrap(),
        CaptureOutcome::Captured(1)
    );
    history
}

#[test]
fn plaintext_round_trip_preserves_history() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("nested/history.json");
    let storage = Storage::new(&path);
    let history = history_with_text("hello world");
    storage.save(&history, None).unwrap();
    assert!(!storage.is_encrypted().unwrap());
    let raw = fs::read_to_string(&path).unwrap();
    assert!(raw.contains("hello world"));
    let loaded = storage.load(None).unwrap();
    assert!(!loaded.encrypted);
    assert_eq!(loaded.history.len(), 1);
    assert_eq!(loaded.history.entries()[0].text, "hello world");
}

#[test]
fn encrypted_round_trip_hides_plaintext_and_authenticates_data() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("history.json");
    let storage = Storage::new(&path);
    let history = history_with_text("a secret that must not appear on disk");
    storage.save(&history, Some(PASSPHRASE)).unwrap();
    assert!(storage.is_encrypted().unwrap());
    let first = fs::read(&path).unwrap();
    assert!(first.starts_with(b"CLIPHST1"));
    assert!(!first
        .windows(b"a secret that must not appear on disk".len())
        .any(|window| window == b"a secret that must not appear on disk"));
    assert!(matches!(
        storage.load(None),
        Err(StorageError::EncryptionRequired)
    ));
    assert!(matches!(
        storage.load(Some("incorrect passphrase")),
        Err(StorageError::DecryptionFailed)
    ));
    let loaded = storage.load(Some(PASSPHRASE)).unwrap();
    assert!(loaded.encrypted);
    assert_eq!(
        loaded.history.entries()[0].text,
        "a secret that must not appear on disk"
    );

    storage.save(&history, Some(PASSPHRASE)).unwrap();
    let second = fs::read(&path).unwrap();
    assert_ne!(first, second);
    let mut tampered = second;
    let last = tampered.last_mut().unwrap();
    *last ^= 1;
    fs::write(&path, tampered).unwrap();
    assert!(matches!(
        storage.load(Some(PASSPHRASE)),
        Err(StorageError::DecryptionFailed)
    ));
}

#[test]
fn rejects_weak_passphrases_without_creating_a_file() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("history.json");
    let storage = Storage::new(&path);
    assert!(matches!(
        storage.save(&history_with_text("text"), Some("short")),
        Err(StorageError::InvalidPassphrase(_))
    ));
    assert!(!path.exists());
}

#[test]
fn clear_removes_encrypted_history_without_a_passphrase() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("history.json");
    let storage = Storage::new(&path);
    storage
        .save(&history_with_text("text"), Some(PASSPHRASE))
        .unwrap();
    assert!(storage.clear().unwrap());
    assert!(!path.exists());
    assert!(!storage.clear().unwrap());
}

#[test]
fn replacing_history_leaves_no_temporary_files() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("history.json");
    let storage = Storage::new(&path);
    let mut history = history_with_text("one");
    storage.save(&history, None).unwrap();
    history.capture("two".to_string(), None, 2_000).unwrap();
    storage.save(&history, None).unwrap();
    assert_eq!(storage.load(None).unwrap().history.len(), 2);
    let files: Vec<_> = fs::read_dir(directory.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(files, ["history.json"]);
}

#[test]
fn unsupported_format_versions_are_rejected() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("history.json");
    let storage = Storage::new(&path);
    storage.save(&history_with_text("text"), None).unwrap();
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    value["format_version"] = serde_json::Value::from(2);
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(matches!(storage.load(None), Err(StorageError::History(_))));
}

#[test]
fn malformed_plaintext_is_rejected() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("history.json");
    fs::write(&path, "not json").unwrap();
    let storage = Storage::new(&path);
    assert!(matches!(storage.load(None), Err(StorageError::Json(_))));
}

#[cfg(unix)]
#[test]
fn history_file_is_owner_only_on_unix() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("history.json");
    let storage = Storage::new(&path);
    storage.save(&history_with_text("text"), None).unwrap();
    let mode = fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}
