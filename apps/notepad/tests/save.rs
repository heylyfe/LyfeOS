mod common;

use common::test_app;
use notepad::editor::EditorError;
use notepad::encoding::Encoding;
use notepad::fake::{Failure, FakeFs};
use notepad::fs::FsBackend;
use notepad::session::AutosaveKind;
use std::path::Path;
use std::sync::Arc;

#[test]
fn save_preserves_encoding_bom_and_line_endings() {
    let fs = Arc::new(FakeFs::new());
    // UTF-16 LE with BOM and CRLF endings.
    let original = "line one\r\nline two\r\n";
    let bytes = notepad::encoding::encode(Encoding::Utf16Le, true, original).unwrap();
    fs.put_file_direct(Path::new("/doc.txt"), &bytes);

    let mut app = test_app(&fs, "/data");
    let id = app.open_file(Path::new("/doc.txt")).unwrap();
    let status = app.status_line(id).unwrap();
    assert_eq!(status.encoding_indicator, "UTF-16 LE (BOM)");
    assert_eq!(status.line_ending, "CRLF");

    app.goto_line(id, 2).unwrap();
    app.insert_text(id, "added ").unwrap();
    app.save_tab(id).unwrap();

    let saved = fs.read_all(Path::new("/doc.txt")).unwrap();
    // Still UTF-16 LE with BOM.
    assert_eq!(&saved[..2], &[0xFF, 0xFE]);
    let text = notepad::encoding::decode(
        notepad::encoding::Detection {
            encoding: Encoding::Utf16Le,
            bom: true,
        },
        &saved,
    )
    .unwrap();
    assert_eq!(text, "line one\r\nadded line two\r\n");
    // CRLF preserved, not silently converted.
    assert!(text.contains("\r\n"));
    assert!(!text.replace("\r\n", "").contains('\n'));
}

#[test]
fn save_preserves_mixed_line_endings_in_unedited_regions() {
    let fs = Arc::new(FakeFs::new());
    fs.put_file_direct(Path::new("/mixed.txt"), b"a\r\nb\nc\r\n");
    let mut app = test_app(&fs, "/data");
    let id = app.open_file(Path::new("/mixed.txt")).unwrap();
    let status = app.status_line(id).unwrap();
    assert_eq!(status.line_ending, "mixed");
    // Edit only line 2.
    app.goto_line(id, 2).unwrap();
    app.insert_text(id, "X").unwrap();
    app.save_tab(id).unwrap();
    let saved = fs.read_all(Path::new("/mixed.txt")).unwrap();
    assert_eq!(saved, b"a\r\nXb\nc\r\n");
}

#[test]
fn failed_atomic_write_leaves_original_intact() {
    let fs = Arc::new(FakeFs::new());
    fs.put_file_direct(Path::new("/doc.txt"), b"original content");
    let mut app = test_app(&fs, "/data");
    let id = app.open_file(Path::new("/doc.txt")).unwrap();
    app.insert_text(id, "EDITED ").unwrap();
    fs.fail(Failure::AtomicWriteTimes(1));
    let result = app.save_tab(id);
    assert!(result.is_err());
    // Original file untouched, tab still dirty.
    assert_eq!(
        fs.read_all(Path::new("/doc.txt")).unwrap(),
        b"original content"
    );
    assert!(app.tab(id).unwrap().dirty);
    // A torn temp file was left behind, not a corrupted target.
    assert_eq!(fs.temp_files().len(), 1);
    // Retry succeeds.
    app.save_tab(id).unwrap();
    assert!(fs
        .read_all(Path::new("/doc.txt"))
        .unwrap()
        .starts_with(b"EDITED original"));
}

#[test]
fn unmappable_character_fails_save_explicitly() {
    let fs = Arc::new(FakeFs::new());
    // Windows-1252 file (0xE9 = é, invalid UTF-8).
    fs.put_file_direct(Path::new("/legacy.txt"), &[b'c', b'a', b'f', 0xE9]);
    let mut app = test_app(&fs, "/data");
    let id = app.open_file(Path::new("/legacy.txt")).unwrap();
    let status = app.status_line(id).unwrap();
    assert_eq!(status.encoding_indicator, "Windows-1252");
    let len = app.tab(id).unwrap().buffer.scanned_len();
    app.set_caret(id, len).unwrap();
    app.insert_text(id, " →").unwrap();
    let result = app.save_tab(id);
    match result {
        Err(EditorError::Encode(e)) => {
            assert_eq!(e.unmappable[0].ch, '→');
        }
        other => panic!("expected encode error, got {other:?}"),
    }
    // File unchanged, tab still dirty: nothing was silently replaced.
    assert_eq!(
        fs.read_all(Path::new("/legacy.txt")).unwrap(),
        &[b'c', b'a', b'f', 0xE9]
    );
    assert!(app.tab(id).unwrap().dirty);
}

#[test]
fn explicit_encoding_change_is_allowed() {
    let fs = Arc::new(FakeFs::new());
    fs.put_file_direct(Path::new("/legacy.txt"), &[b'c', b'a', b'f', 0xE9]);
    let mut app = test_app(&fs, "/data");
    let id = app.open_file(Path::new("/legacy.txt")).unwrap();
    app.set_encoding(id, Encoding::Utf8, false).unwrap();
    let len = app.tab(id).unwrap().buffer.scanned_len();
    app.set_caret(id, len).unwrap();
    app.insert_text(id, " →").unwrap();
    app.save_tab(id).unwrap();
    let saved = fs.read_all(Path::new("/legacy.txt")).unwrap();
    let text = String::from_utf8(saved).unwrap();
    assert_eq!(text, "café →");
}

#[test]
fn crash_recovery_restores_unsaved_file_tab_via_script() {
    let fs = Arc::new(FakeFs::new());
    fs.put_file_direct(Path::new("/doc.txt"), b"base text\n");
    let data = "/data";
    let edited = {
        let mut app = test_app(&fs, data);
        let id = app.open_file(Path::new("/doc.txt")).unwrap();
        app.goto_line(id, 1).unwrap();
        let len = app.tab(id).unwrap().buffer.scanned_len();
        app.set_caret(id, len).unwrap();
        app.insert_text(id, "unsaved edit ").unwrap();
        app.autosave_now(id).unwrap();
        assert_eq!(app.tab(id).unwrap().autosave_kind, AutosaveKind::Script);
        let tab = app.tab_mut(id).unwrap();
        let len = tab.buffer.scanned_len();
        tab.buffer.slice(0, len).unwrap()
    }; // app dropped without saving: simulated crash

    let mut app2 = test_app(&fs, data);
    let report = app2.restore_session().unwrap();
    assert_eq!(report.restored, 1);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let tab = app2.active_tab().expect("restored tab");
    assert!(tab.dirty);
    let text = {
        let tab = app2.active_tab_mut().unwrap();
        let len = tab.buffer.scanned_len();
        tab.buffer.slice(0, len).unwrap()
    };
    assert_eq!(text, edited);
    assert!(text.contains("unsaved edit"));
    // The on-disk file was never touched by the crash.
    assert_eq!(fs.read_all(Path::new("/doc.txt")).unwrap(), b"base text\n");
}

#[test]
fn crash_recovery_restores_unnamed_tab_via_full_text() {
    let fs = Arc::new(FakeFs::new());
    let data = "/data";
    {
        let mut app = test_app(&fs, data);
        let id = app.new_tab();
        app.insert_text(id, "draft note text").unwrap();
        app.autosave_now(id).unwrap();
        assert_eq!(app.tab(id).unwrap().autosave_kind, AutosaveKind::FullText);
    }
    let mut app2 = test_app(&fs, data);
    let report = app2.restore_session().unwrap();
    assert_eq!(report.restored, 1);
    let tab = app2.active_tab().expect("restored tab");
    assert!(tab.dirty);
    assert!(tab.path.is_none());
    let text = {
        let tab = app2.active_tab_mut().unwrap();
        let len = tab.buffer.scanned_len();
        tab.buffer.slice(0, len).unwrap()
    };
    assert_eq!(text, "draft note text");
}

#[test]
fn restore_does_not_replay_script_onto_externally_changed_file() {
    let fs = Arc::new(FakeFs::new());
    fs.put_file_direct(Path::new("/doc.txt"), b"base\n");
    let data = "/data";
    {
        let mut app = test_app(&fs, data);
        let id = app.open_file(Path::new("/doc.txt")).unwrap();
        let len = app.tab(id).unwrap().buffer.scanned_len();
        app.set_caret(id, len).unwrap();
        app.insert_text(id, "local edit").unwrap();
        app.autosave_now(id).unwrap();
    }
    // Another program changes the file before recovery.
    fs.put_file_direct(Path::new("/doc.txt"), b"EXTERNAL CHANGE\n");
    let mut app2 = test_app(&fs, data);
    let report = app2.restore_session().unwrap();
    assert_eq!(report.restored, 1); // opened clean
    assert_eq!(report.warnings.len(), 1);
    assert!(report.warnings[0].contains("changed externally"));
    let tab = app2.active_tab().unwrap();
    assert!(!tab.dirty);
    let text = {
        let tab = app2.active_tab_mut().unwrap();
        let len = tab.buffer.scanned_len();
        tab.buffer.slice(0, len).unwrap()
    };
    assert_eq!(text, "EXTERNAL CHANGE\n");
}

#[test]
fn clean_tabs_reopen_after_crash() {
    let fs = Arc::new(FakeFs::new());
    fs.put_file_direct(Path::new("/a.txt"), b"aaa");
    fs.put_file_direct(Path::new("/b.txt"), b"bbb");
    let data = "/data";
    {
        let mut app = test_app(&fs, data);
        app.open_file(Path::new("/a.txt")).unwrap();
        app.open_file(Path::new("/b.txt")).unwrap();
    }
    let mut app2 = test_app(&fs, data);
    let report = app2.restore_session().unwrap();
    assert_eq!(report.restored, 2);
    assert_eq!(app2.tabs().len(), 2);
    assert!(app2.tabs().iter().all(|t| !t.dirty));
}

#[test]
fn successful_save_clears_autosave() {
    let fs = Arc::new(FakeFs::new());
    let data = "/data";
    let mut app = test_app(&fs, data);
    let id = app.new_tab();
    app.insert_text(id, "text").unwrap();
    app.autosave_now(id).unwrap();
    let autosave = app.tab(id).unwrap().autosave_file.clone().unwrap();
    assert!(fs.exists(&autosave));
    app.save_tab_as(id, Path::new("/saved.txt")).unwrap();
    assert!(!fs.exists(&autosave));
    assert_eq!(app.tab(id).unwrap().autosave_kind, AutosaveKind::None);
    assert!(!app.tab(id).unwrap().dirty);
}

#[test]
fn close_tab_refuses_unsaved_changes() {
    let fs = Arc::new(FakeFs::new());
    let mut app = test_app(&fs, "/data");
    let id = app.new_tab();
    app.insert_text(id, "dirty").unwrap();
    match app.close_tab(id) {
        Err(EditorError::UnsavedChanges(tid)) => assert_eq!(tid, id),
        other => panic!("expected UnsavedChanges, got {other:?}"),
    }
    app.close_tab_force(id).unwrap();
    assert_eq!(app.tabs().len(), 0);
}

#[test]
fn autosave_threshold_triggers_automatically() {
    let fs = Arc::new(FakeFs::new());
    fs.put_file_direct(Path::new("/doc.txt"), b"base");
    let mut app = test_app(&fs, "/data");
    // Threshold is 8 edits by default.
    let id = app.open_file(Path::new("/doc.txt")).unwrap();
    for _ in 0..7 {
        app.insert_text(id, "x").unwrap();
    }
    assert_eq!(app.tab(id).unwrap().autosave_kind, AutosaveKind::None);
    app.insert_text(id, "x").unwrap();
    assert_eq!(app.tab(id).unwrap().autosave_kind, AutosaveKind::Script);
}
