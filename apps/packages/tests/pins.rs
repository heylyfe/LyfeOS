mod common;

use common::TestDir;
use packages::pins::PinError;
use packages::PinStore;
use std::fs;

#[test]
fn pins_persist_and_scope_update_holds_by_source() {
    let directory = TestDir::new("pin-round-trip");
    let path = directory.path().join("nested/pins.db");
    let mut store = PinStore::load(&path).expect("empty store");
    assert!(store.is_empty());

    store
        .pin(
            "winget",
            "Contoso.Editor",
            "2.4.1",
            Some("first line\nsecond\tline ☃".to_owned()),
        )
        .expect("pin WinGet package");
    store
        .pin("fake", "Contoso.Editor", "9.0.0", None)
        .expect("pin fake package");
    drop(store);

    let mut loaded = PinStore::load(&path).expect("reload store");
    assert_eq!(loaded.len(), 2);
    assert_eq!(
        loaded
            .get("winget", "Contoso.Editor")
            .expect("WinGet pin")
            .reason
            .as_deref(),
        Some("first line\nsecond\tline ☃")
    );
    assert!(!loaded.update_allowed("winget", "Contoso.Editor", "2.4.1", "2.4.2"));
    assert!(loaded.update_allowed("winget", "Contoso.Editor", "2.4.0", "2.4.2"));
    assert!(!loaded.update_allowed("fake", "Contoso.Editor", "9.0.0", "9.0.1"));

    assert!(loaded.unpin("winget", "Contoso.Editor").expect("unpin"));
    assert!(!loaded
        .unpin("winget", "Contoso.Editor")
        .expect("missing unpin"));
    drop(loaded);

    let reloaded = PinStore::load(&path).expect("reload after unpin");
    assert!(!reloaded.is_pinned("winget", "Contoso.Editor"));
    assert!(reloaded.is_pinned("fake", "Contoso.Editor"));
}

#[test]
fn corrupt_store_is_rejected_without_being_overwritten() {
    let directory = TestDir::new("corrupt-pins");
    let path = directory.path().join("pins.db");
    fs::write(&path, "not a pin store\n").expect("write corrupt store");

    assert!(matches!(
        PinStore::load(&path),
        Err(PinError::InvalidData(_))
    ));
    assert_eq!(
        fs::read_to_string(&path).expect("read corrupt store"),
        "not a pin store\n"
    );
}

#[test]
fn empty_pin_fields_are_rejected() {
    let directory = TestDir::new("invalid-pins");
    let path = directory.path().join("pins.db");
    let mut store = PinStore::load(&path).expect("empty store");

    assert!(matches!(
        store.pin("winget", "Contoso.Editor", "", None),
        Err(PinError::InvalidInput(_))
    ));
    assert!(store.is_empty());
}
