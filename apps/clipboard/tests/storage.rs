use clipboard_history::{
    export_pin_bundle, import_pin_bundle, ClipboardContent, History, HistoryConfig, PinDraft,
    PinStorage, PinStore, Storage, StorageError,
};
use std::fs;
use std::path::Path;

const PASSPHRASE: &str = "correct horse battery staple";

fn history_with_text(text: &str) -> History {
    let mut history = History::new(HistoryConfig {
        max_age_seconds: None,
        ..HistoryConfig::default()
    })
    .unwrap();
    history
        .capture(text.to_string(), Some("test"), 1_000)
        .unwrap();
    history
}

fn pins_with_text(text: &str) -> PinStore {
    let mut pins = PinStore::default();
    pins.create_pin(
        PinDraft::new(
            ClipboardContent::text(text.to_string()),
            "Label",
            "General",
            Some("test"),
            1_000,
        ),
        &HistoryConfig::default(),
    )
    .unwrap();
    pins
}

#[test]
fn plaintext_history_round_trip_preserves_content() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("nested/history.json");
    let storage = Storage::new(&path);
    storage
        .save(&history_with_text("hello world"), None)
        .unwrap();
    assert!(!storage.is_encrypted().unwrap());
    let loaded = storage.load(None).unwrap();
    assert!(!loaded.encrypted);
    assert_eq!(loaded.history.entries()[0].text(), Some("hello world"));
}

#[test]
fn encrypted_history_rejects_wrong_passphrases_and_tampering() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("history.json");
    let storage = Storage::new(&path);
    let history = history_with_text("a secret that must not appear on disk");
    storage.save(&history, Some(PASSPHRASE)).unwrap();
    let raw = fs::read(&path).unwrap();
    assert!(raw.starts_with(b"CLIPHST1"));
    let secret = b"a secret that must not appear on disk";
    assert!(!raw.windows(secret.len()).any(|window| window == secret));
    assert!(matches!(
        storage.load(None),
        Err(StorageError::EncryptionRequired)
    ));
    assert!(matches!(
        storage.load(Some("incorrect passphrase")),
        Err(StorageError::DecryptionFailed)
    ));
    assert_eq!(
        storage.load(Some(PASSPHRASE)).unwrap().history.entries()[0].text(),
        Some("a secret that must not appear on disk")
    );

    let mut tampered = raw;
    *tampered.last_mut().unwrap() ^= 1;
    fs::write(&path, tampered).unwrap();
    assert!(matches!(
        storage.load(Some(PASSPHRASE)),
        Err(StorageError::DecryptionFailed)
    ));
}

#[test]
fn pin_store_round_trips_with_optional_encryption() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("pins.json");
    let storage = PinStorage::new(&path);
    let pins = pins_with_text("pin body");
    storage.save(&pins, Some(PASSPHRASE)).unwrap();
    assert!(storage.is_encrypted().unwrap());
    let loaded = storage.load(Some(PASSPHRASE)).unwrap();
    assert!(loaded.encrypted);
    assert_eq!(loaded.pins.len(), 1);
    assert_eq!(loaded.pins.pins()[0].content.summary(20), "pin body");
    assert!(matches!(
        storage.load(Some("incorrect passphrase")),
        Err(StorageError::DecryptionFailed)
    ));
}

#[test]
fn history_clear_and_retention_preserve_pin_file() {
    let directory = tempfile::tempdir().unwrap();
    let history_path = directory.path().join("history.json");
    let pins_path = directory.path().join("pins.json");
    let history_storage = Storage::new(&history_path);
    let pin_storage = PinStorage::new(&pins_path);
    let mut history = History::new(HistoryConfig {
        max_entries: 1,
        max_age_seconds: None,
        ..HistoryConfig::default()
    })
    .unwrap();
    history.capture("one".to_string(), None, 1_000).unwrap();
    history.capture("two".to_string(), None, 2_000).unwrap();
    history_storage.save(&history, None).unwrap();
    pin_storage.save(&pins_with_text("keep me"), None).unwrap();

    assert!(history_storage.clear().unwrap());
    assert!(!history_path.exists());
    assert_eq!(pin_storage.load(None).unwrap().pins.len(), 1);

    history_storage.save(&history, None).unwrap();
    history.apply_retention(3_000);
    history_storage.save(&history, None).unwrap();
    assert_eq!(pin_storage.load(None).unwrap().pins.len(), 1);
    assert_eq!(
        pin_storage.load(None).unwrap().pins.pins()[0]
            .content
            .summary(20),
        "keep me"
    );
}

#[test]
fn pin_exchange_is_local_encrypted_and_domain_separated() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("export.json");
    let source = pins_with_text("exported pin");
    let bundle = source.export_bundle().unwrap();
    export_pin_bundle(&bundle, &path, Some(PASSPHRASE)).unwrap();
    let imported = import_pin_bundle(&path, Some(PASSPHRASE)).unwrap();
    assert_eq!(imported.pins.len(), 1);

    let mut destination = PinStore::default();
    let report = destination
        .import_bundle(&imported, 2_000, &HistoryConfig::default(), false)
        .unwrap();
    assert_eq!(report.pins_added, 1);
    assert_eq!(destination.len(), 1);

    assert!(matches!(
        import_pin_bundle(&path, Some("incorrect passphrase")),
        Err(StorageError::DecryptionFailed)
    ));
    let pins_storage = PinStorage::new(&path);
    assert!(matches!(
        pins_storage.load(Some(PASSPHRASE)),
        Err(StorageError::DecryptionFailed)
    ));
    assert!(matches!(
        export_pin_bundle(&bundle, Path::new("https://example.test/export"), None),
        Err(StorageError::InvalidPath(_))
    ));
}

#[test]
fn weak_passphrases_and_malformed_files_are_rejected() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("history.json");
    let storage = Storage::new(&path);
    assert!(matches!(
        storage.save(&history_with_text("text"), Some("short")),
        Err(StorageError::InvalidPassphrase(_))
    ));
    assert!(!path.exists());
    fs::write(&path, "not json").unwrap();
    assert!(matches!(storage.load(None), Err(StorageError::Json(_))));
}

#[test]
fn replacing_files_leaves_no_temporary_files() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("pins.json");
    let storage = PinStorage::new(&path);
    storage.save(&pins_with_text("one"), None).unwrap();
    storage.save(&pins_with_text("two"), None).unwrap();
    let files: Vec<_> = fs::read_dir(directory.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(files, ["pins.json"]);
}

#[cfg(unix)]
#[test]
fn history_and_pin_files_are_owner_only_on_unix() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().unwrap();
    let history_path = directory.path().join("history.json");
    let pins_path = directory.path().join("pins.json");
    Storage::new(&history_path)
        .save(&history_with_text("text"), None)
        .unwrap();
    PinStorage::new(&pins_path)
        .save(&pins_with_text("pin"), None)
        .unwrap();
    for path in [history_path, pins_path] {
        let mode = fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}
