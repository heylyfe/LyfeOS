use clipboard_history::{
    send_to_notepad_vault, ClipboardContent, ClipboardEntry, ExclusionReason, HistoryConfig,
    NotepadError, NotepadOutcome, SensitiveKind,
};
use std::fs;
use std::path::{Path, PathBuf};

fn entry(id: u64, content: ClipboardContent, source_app: Option<&str>) -> ClipboardEntry {
    ClipboardEntry {
        id,
        content,
        source_app: source_app.map(str::to_string),
        captured_at_unix_ms: 1_700_000_000_000,
    }
}

fn created(outcome: NotepadOutcome) -> PathBuf {
    match outcome {
        NotepadOutcome::Created(path) => path,
        NotepadOutcome::Skipped(reason) => panic!("unexpected skip: {reason}"),
    }
}

fn export(
    entry: &ClipboardEntry,
    folder: &Path,
    title: Option<&str>,
) -> Result<NotepadOutcome, NotepadError> {
    send_to_notepad_vault(
        entry,
        &HistoryConfig::default(),
        folder,
        title,
        1_709_164_800_000,
    )
}

#[test]
fn text_notes_have_markdown_metadata_dates_and_collision_safe_names() {
    let directory = tempfile::tempdir().unwrap();
    let folder = directory.path().join("Chosen Notes");
    let entry = entry(
        7,
        ClipboardContent::text("Hello **Markdown**".to_string()),
        Some("editor"),
    );
    let first = created(export(&entry, &folder, Some("Hello / World")).unwrap());
    assert_eq!(
        first.file_name().unwrap().to_string_lossy(),
        "2024-02-29-clipboard-7-hello-world.md"
    );
    let first_bytes = fs::read(&first).unwrap();
    let note = String::from_utf8(first_bytes.clone()).unwrap();
    assert!(note.starts_with("---\ntitle: \"Hello / World\"\ndate: \"2024-02-29\"\n"));
    assert!(note.contains("history_id: 7\n"));
    assert!(note.contains("captured_at_unix_ms: 1700000000000\n"));
    assert!(note.contains("source_app: \"editor\"\n"));
    assert!(note.contains("content_kind: \"text\"\n"));
    assert!(note.ends_with("Hello **Markdown**\n"));

    let second = created(export(&entry, &folder, Some("Hello / World")).unwrap());
    assert_eq!(
        second.file_name().unwrap().to_string_lossy(),
        "2024-02-29-clipboard-7-hello-world-2.md"
    );
    assert_ne!(first, second);
    assert_eq!(fs::read(&first).unwrap(), first_bytes);
    assert!(second.exists());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&first).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}

#[test]
fn excluded_sources_and_sensitive_content_are_skipped_before_folder_creation() {
    let directory = tempfile::tempdir().unwrap();
    let folder = directory.path().join("must-not-exist");
    let excluded = entry(
        1,
        ClipboardContent::text("ordinary text".to_string()),
        Some("C:\\Program Files\\KeePassXC\\KeePassXC.exe"),
    );
    assert_eq!(
        export(&excluded, &folder, None).unwrap(),
        NotepadOutcome::Skipped(ExclusionReason::ExcludedApplication)
    );
    assert!(!folder.exists());

    let sensitive = entry(
        2,
        ClipboardContent::text(
            "Title,Username,Password,URL\nexample,user,fake-value,https://example.test".to_string(),
        ),
        Some("editor"),
    );
    assert_eq!(
        export(&sensitive, &folder, None).unwrap(),
        NotepadOutcome::Skipped(ExclusionReason::Sensitive(
            SensitiveKind::PasswordManagerFormat
        ))
    );
    assert!(!folder.exists());

    let excluded_image = entry(
        8,
        ClipboardContent::image(1, 1, &[1, 2, 3, 4]).unwrap(),
        Some("KeePassXC"),
    );
    assert_eq!(
        export(&excluded_image, &folder, None).unwrap(),
        NotepadOutcome::Skipped(ExclusionReason::ExcludedApplication)
    );
    assert!(!folder.exists());
}

#[test]
fn file_lists_and_rich_text_have_explicit_markdown_representations() {
    let directory = tempfile::tempdir().unwrap();
    let files = entry(
        3,
        ClipboardContent::files(vec!["C:\\Users\\Owner\\note.txt".to_string()]),
        Some("explorer"),
    );
    let path = created(export(&files, directory.path(), Some("Paths")).unwrap());
    let note = fs::read_to_string(path).unwrap();
    assert!(note.contains("```json"));
    assert!(note.contains("note.txt"));
    assert!(note.contains("content_kind: \"files\""));

    let rich = entry(
        4,
        ClipboardContent::rich_text("plain fallback".to_string(), b"{\\rtf1\\ansi body}").unwrap(),
        Some("editor"),
    );
    let path = created(export(&rich, directory.path(), Some("Rich")).unwrap());
    let note = fs::read_to_string(path).unwrap();
    assert!(note.contains("RTF formatting is not preserved"));
    assert!(note.contains("plain fallback"));
    assert!(!note.contains("{\\rtf1"));
}

#[test]
fn image_exports_create_png_attachments_and_collision_safe_markdown_notes() {
    let directory = tempfile::tempdir().unwrap();
    let folder = directory.path().join("vault/Inbox");
    let image = entry(
        5,
        ClipboardContent::image(1, 1, &[1, 2, 3, 4]).unwrap(),
        Some("editor"),
    );
    let first = created(export(&image, &folder, Some("Shot")).unwrap());
    assert_eq!(
        first.file_name().unwrap().to_string_lossy(),
        "2024-02-29-clipboard-5-shot.md"
    );
    let first_note = fs::read(&first).unwrap();
    let note = String::from_utf8(first_note.clone()).unwrap();
    assert!(note.contains("content_kind: \"image\""));
    assert!(note.contains("![](../Attachments/2024-02-29-clipboard-5-shot.png)"));
    let attachment = directory
        .path()
        .join("vault/Attachments/2024-02-29-clipboard-5-shot.png");
    let first_image = fs::read(&attachment).unwrap();
    let decoded = image::load_from_memory(&first_image).unwrap().to_rgba8();
    assert_eq!(decoded.dimensions(), (1, 1));
    assert_eq!(decoded.get_pixel(0, 0).0, [1, 2, 3, 4]);

    let second = created(export(&image, &folder, Some("Shot")).unwrap());
    assert_eq!(
        second.file_name().unwrap().to_string_lossy(),
        "2024-02-29-clipboard-5-shot-2.md"
    );
    assert!(fs::read_to_string(second)
        .unwrap()
        .contains("![](../Attachments/2024-02-29-clipboard-5-shot-2.png)"));
    assert!(directory
        .path()
        .join("vault/Attachments/2024-02-29-clipboard-5-shot-2.png")
        .is_file());
    assert_eq!(fs::read(&first).unwrap(), first_note);
    assert_eq!(fs::read(&attachment).unwrap(), first_image);
}

#[test]
fn invalid_export_inputs_are_rejected_without_files() {
    let directory = tempfile::tempdir().unwrap();
    let folder = directory.path().join("notes");
    let image = entry(
        5,
        ClipboardContent::image(1, 1, &[1, 2, 3, 4]).unwrap(),
        Some("editor"),
    );
    let custom = directory.path().join("Custom");
    assert!(matches!(
        export(&image, &custom, None),
        Err(NotepadError::InvalidImageFolder)
    ));
    assert!(!custom.exists());

    let text = entry(
        6,
        ClipboardContent::text("text".to_string()),
        Some("editor"),
    );
    assert!(matches!(
        export(&text, Path::new("relative-folder"), None),
        Err(NotepadError::InvalidFolder)
    ));
    #[cfg(not(windows))]
    assert!(matches!(
        export(&text, Path::new("C:\\Notes"), None),
        Err(NotepadError::InvalidFolder)
    ));
    #[cfg(windows)]
    assert!(matches!(
        export(&text, Path::new("/notes"), None),
        Err(NotepadError::InvalidFolder)
    ));
    assert!(matches!(
        export(&text, Path::new("\\\\server\\share"), None),
        Err(NotepadError::InvalidFolder)
    ));
    assert!(matches!(
        export(&text, &folder, Some("  ")),
        Err(NotepadError::InvalidTitle)
    ));
    assert!(!folder.exists());
}
