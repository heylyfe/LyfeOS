use clipboard_history::{
    matches_query, ClipboardContent, ContentError, MAX_FILE_PATHS, MAX_TEXT_BYTES,
};

#[test]
fn text_validation_and_redaction_work() {
    let content = ClipboardContent::text("hello secret text");
    content.validate().unwrap();
    assert_eq!(content.byte_len(), 17);
    assert!(!format!("{content:?}").contains("hello secret text"));
    assert!(matches!(
        ClipboardContent::text(" ").validate(),
        Err(ContentError::Empty)
    ));
    assert!(matches!(
        ClipboardContent::text("x".repeat(MAX_TEXT_BYTES + 1)).validate(),
        Err(ContentError::TooLarge(_))
    ));
}

#[test]
fn rich_text_round_trips_and_validates_rtf() {
    let content =
        ClipboardContent::rich_text("fallback".to_string(), b"{\\rtf1\\ansi secret}").unwrap();
    content.validate().unwrap();
    let ClipboardContent::RichText(rich) = &content else {
        panic!("wrong content kind");
    };
    assert_eq!(rich.decoded_rtf().unwrap(), b"{\\rtf1\\ansi secret}");
    assert!(content.searchable_text().contains("fallback"));

    let invalid = ClipboardContent::rich_text("fallback".to_string(), b"not rtf").unwrap();
    assert!(matches!(invalid.validate(), Err(ContentError::InvalidRtf)));
}

#[test]
fn images_validate_dimensions_and_exact_rgba_length() {
    let rgba = [255, 0, 0, 255, 0, 255, 0, 128];
    let content = ClipboardContent::image(2, 1, &rgba).unwrap();
    content.validate().unwrap();
    let ClipboardContent::Image(image) = &content else {
        panic!("wrong content kind");
    };
    assert_eq!(image.decoded_rgba().unwrap(), rgba);
    assert_eq!(content.summary(20), "Image 2×1");

    assert!(matches!(
        ClipboardContent::image(2, 2, &rgba).unwrap().validate(),
        Err(ContentError::InvalidImage)
    ));
    assert!(matches!(
        ClipboardContent::image(0, 1, &[]).unwrap().validate(),
        Err(ContentError::InvalidImage)
    ));
}

#[test]
fn file_lists_are_absolute_local_metadata_only() {
    let content = ClipboardContent::files(vec![
        "C:\\Users\\me\\document.txt".to_string(),
        "/tmp/document.txt".to_string(),
    ]);
    content.validate().unwrap();
    assert!(content.searchable_text().contains("document.txt"));

    for path in [
        "relative.txt",
        "\\\\server\\share\\secret.txt",
        "//server/share/secret.txt",
        "https://example.test/secret.txt",
        "\\??\\C:\\secret.txt",
    ] {
        assert!(matches!(
            ClipboardContent::files(vec![path.to_string()]).validate(),
            Err(ContentError::InvalidPath)
        ));
    }
    assert!(matches!(
        ClipboardContent::files(vec!["/tmp/a".to_string(); MAX_FILE_PATHS + 1]).validate(),
        Err(ContentError::InvalidFileCount)
    ));
}

#[test]
fn search_is_case_insensitive_and_requires_all_terms() {
    assert!(matches_query(
        "EMAIL example",
        &["My Email", "user@example.test"]
    ));
    assert!(!matches_query(
        "email missing",
        &["My Email", "user@example.test"]
    ));
    assert!(matches_query("", &["anything"]));
    assert!(!matches_query(&"x".repeat(129), &["x"]));
}
