mod common;

use screenshot::{
    decode_png, send_frame_to_vault, ClipboardError, FakeClipboard, Frame, RetryPolicy,
    VaultExportError,
};
use std::path::Path;

fn frame() -> Frame {
    Frame::packed_bgra(2, 2, vec![255; 2 * 2 * 4]).unwrap()
}

#[test]
fn vault_export_saves_png_copies_markdown_and_never_overwrites() {
    let directory = common::TempDir::new();
    let mut clipboard = FakeClipboard::default();
    let first = send_frame_to_vault(
        &mut clipboard,
        &frame(),
        directory.path(),
        0,
        RetryPolicy::default(),
        &mut |_| {},
    )
    .unwrap();
    let first_bytes = std::fs::read(&first.attachment.absolute_path).unwrap();
    let second = send_frame_to_vault(
        &mut clipboard,
        &frame(),
        directory.path(),
        0,
        RetryPolicy::default(),
        &mut |_| {},
    )
    .unwrap();

    assert_eq!(
        first.attachment.markdown,
        "![](/Attachments/screenshot-19700101-000000-000Z.png)"
    );
    assert_eq!(
        second.attachment.markdown,
        "![](/Attachments/screenshot-19700101-000000-000Z-2.png)"
    );
    assert_eq!(first.clipboard_attempts, 1);
    assert_eq!(second.clipboard_attempts, 1);
    assert_eq!(
        clipboard.texts,
        vec![first.attachment.markdown, second.attachment.markdown]
    );
    assert!(clipboard.writes.is_empty());
    assert_eq!(
        std::fs::read(&first.attachment.absolute_path).unwrap(),
        first_bytes
    );
    assert_eq!(
        decode_png(&first_bytes).unwrap().to_rgba(),
        frame().to_rgba()
    );
    assert!(second.attachment.absolute_path.exists());
}

#[test]
fn vault_clipboard_failure_preserves_the_saved_attachment_and_reports_its_path() {
    let directory = common::TempDir::new();
    let mut clipboard = FakeClipboard::default();
    clipboard.fail_next(ClipboardError::Locked);
    let policy = RetryPolicy {
        attempts: 1,
        ..RetryPolicy::default()
    };
    let error = send_frame_to_vault(
        &mut clipboard,
        &frame(),
        directory.path(),
        0,
        policy,
        &mut |_| {},
    )
    .unwrap_err();

    let VaultExportError::Clipboard { attachment, .. } = &error else {
        panic!("expected a clipboard error with the saved attachment");
    };
    assert!(attachment.absolute_path.exists());
    assert!(error
        .to_string()
        .contains(&attachment.absolute_path.display().to_string()));
    assert!(clipboard.texts.is_empty());
}

#[test]
fn vault_export_rejects_an_unsafe_root_before_writing_or_copying() {
    let mut clipboard = FakeClipboard::default();
    let error = send_frame_to_vault(
        &mut clipboard,
        &frame(),
        Path::new("relative/vault"),
        0,
        RetryPolicy::default(),
        &mut |_| {},
    )
    .unwrap_err();
    assert!(matches!(error, VaultExportError::InvalidFolder(_)));
    assert!(clipboard.texts.is_empty());
    assert!(clipboard.writes.is_empty());
}
