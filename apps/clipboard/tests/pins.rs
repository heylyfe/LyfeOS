use clipboard_history::{
    ClipboardContent, HistoryConfig, PinDraft, PinError, PinStore, SensitiveKind,
    GENERAL_CATEGORY_ID,
};

fn policy() -> HistoryConfig {
    HistoryConfig::default()
}

fn create_pin(store: &mut PinStore, text: &str, label: &str, category: &str, now: u64) -> u64 {
    store
        .create_pin(
            PinDraft::new(
                ClipboardContent::text(text.to_string()),
                label,
                category,
                Some("editor"),
                now,
            ),
            &policy(),
        )
        .unwrap()
}

fn try_pin(
    store: &mut PinStore,
    text: &str,
    label: &str,
    app: Option<&str>,
    allow: bool,
) -> Result<u64, PinError> {
    store.create_pin(
        PinDraft::new(
            ClipboardContent::text(text.to_string()),
            label,
            "General",
            app,
            1,
        )
        .allow_sensitive(allow),
        &policy(),
    )
}

#[test]
fn categories_pins_search_and_shortcuts_are_ordered() {
    let mut store = PinStore::default();
    store.validate().unwrap();
    let first = create_pin(&mut store, "first@example.test", "First", "Emails", 1);
    let second = create_pin(&mut store, "second@example.test", "Second", "Emails", 2);
    let third = create_pin(&mut store, "fn main() {}", "Code", "Code snippets", 3);
    assert_ne!(first, second);
    assert_ne!(second, third);
    assert_eq!(store.categories().len(), 3);
    assert_eq!(store.search("emails first"), vec![first]);
    assert_eq!(store.search("code snippets"), vec![third]);
    assert_eq!(store.shortcut_pins(""), vec![first, second, third]);
    store.validate().unwrap();
}

#[test]
fn pins_can_be_edited_moved_and_reordered() {
    let mut store = PinStore::default();
    let first = create_pin(&mut store, "one", "One", "General", 1);
    let second = create_pin(&mut store, "two", "Two", "General", 2);
    let third = create_pin(&mut store, "three", "Three", "General", 3);
    store.move_pin(first, GENERAL_CATEGORY_ID, 2, 4).unwrap();
    assert_eq!(store.search(""), vec![second, third, first]);
    store.validate().unwrap();

    store
        .update_pin(
            second,
            PinDraft::new(
                ClipboardContent::text("new text".to_string()),
                "Edited",
                "Addresses",
                Some("editor"),
                5,
            ),
            &policy(),
        )
        .unwrap();
    assert_eq!(store.pin(second).unwrap().label, "Edited");
    assert_eq!(store.pin(second).unwrap().content.summary(20), "new text");
    assert_eq!(store.search(""), vec![third, first, second]);
    store.validate().unwrap();

    store.move_pin(third, GENERAL_CATEGORY_ID, 0, 6).unwrap();
    store.validate().unwrap();
}

#[test]
fn category_edit_reorder_and_delete_preserve_pins() {
    let mut store = PinStore::default();
    let email = store.create_category("Emails", 1).unwrap();
    let code = store.create_category("Code", 2).unwrap();
    let pin = create_pin(&mut store, "user@example.test", "Email", "Emails", 3);
    store.rename_category(email, "Mail").unwrap();
    store.move_category(code, 1).unwrap();
    store.move_category(code, 0).unwrap();
    assert_eq!(store.categories()[1].name, "Code");
    store.validate().unwrap();
    assert_eq!(store.delete_category(email).unwrap(), 1);
    assert_eq!(store.pin(pin).unwrap().category_id, GENERAL_CATEGORY_ID);
    assert_eq!(store.len(), 1);
    store.validate().unwrap();
    assert!(store.delete_category(GENERAL_CATEGORY_ID).is_err());
}

#[test]
fn sensitive_pin_policy_blocks_or_requires_explicit_override() {
    let mut store = PinStore::default();
    let error = try_pin(
        &mut store,
        "ordinary text",
        "Blocked",
        Some("KeePassXC.exe"),
        true,
    )
    .unwrap_err();
    assert!(matches!(error, PinError::SensitiveBlocked(_)));

    let error = try_pin(
        &mut store,
        "Title,Username,Password\na,b,c",
        "Blocked",
        None,
        true,
    )
    .unwrap_err();
    assert!(matches!(error, PinError::SensitiveBlocked(_)));

    let error = try_pin(&mut store, "api_key=abc123", "Warning", None, false).unwrap_err();
    assert!(matches!(
        error,
        PinError::SensitiveWarning(SensitiveKind::CredentialAssignment)
    ));
    assert!(store.is_empty());

    let id = try_pin(&mut store, "api_key=abc123", "Warning", None, true).unwrap();
    assert_eq!(store.pin(id).unwrap().label, "Warning");
}

#[test]
fn import_merges_without_overwriting_and_is_atomic_on_warnings() {
    let mut source = PinStore::default();
    create_pin(&mut source, "user@example.test", "Email", "Emails", 1);
    let bundle = source.export_bundle().unwrap();
    let mut destination = PinStore::default();
    let existing = create_pin(&mut destination, "existing", "Existing", "General", 1);
    let report = destination
        .import_bundle(&bundle, 2, &policy(), false)
        .unwrap();
    assert_eq!(report.categories_added, 1);
    assert_eq!(report.pins_added, 1);
    assert_eq!(destination.len(), 2);
    assert!(destination.pin(existing).is_some());
    destination.validate().unwrap();

    let mut warned = bundle.clone();
    warned.pins[0].content = ClipboardContent::text("token=abc123".to_string());
    let error = destination
        .import_bundle(&warned, 3, &policy(), false)
        .unwrap_err();
    assert!(matches!(error, PinError::SensitiveWarning(_)));
    assert_eq!(destination.len(), 2);
    destination.validate().unwrap();
}

#[test]
fn pin_deletion_returns_content_and_compacts_positions() {
    let mut store = PinStore::default();
    let first = create_pin(&mut store, "one", "One", "General", 1);
    let second = create_pin(&mut store, "two", "Two", "General", 2);
    let content = store.delete_pin(first).unwrap();
    assert_eq!(content.summary(10), "one");
    assert_eq!(store.pin(second).unwrap().position, 0);
    store.validate().unwrap();
}
