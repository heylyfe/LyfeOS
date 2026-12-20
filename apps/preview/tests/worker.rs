#![cfg(any(target_os = "linux", target_os = "windows"))]

mod common;

use common::TestDir;
use preview::{
    render_path, DocumentBlock, Preview, PreviewError, PreviewKind, PreviewOptions,
    ProcessRenderer, Renderer,
};
use std::io::{Cursor, Write};
use std::process::Command;
use std::time::Duration;
use zip::write::SimpleFileOptions;

fn worker() -> ProcessRenderer {
    ProcessRenderer::new(env!("CARGO_BIN_EXE_preview-worker"))
}

#[cfg(target_os = "linux")]
#[test]
fn sandbox_diagnostic_verifies_limits_and_denied_syscalls() {
    let status = Command::new(env!("CARGO_BIN_EXE_preview-worker"))
        .arg("--memory-limit")
        .arg("536870912")
        .arg("--cpu-seconds")
        .arg("5")
        .arg("--self-test")
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn parent_self_test_checks_loopback_and_process_lockdown() {
    let status = Command::new(env!("CARGO_BIN_EXE_preview-worker"))
        .arg("--parent-self-test")
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn worker_renders_text_svg_and_docx_over_bounded_ipc() {
    let renderer = worker();
    let options = PreviewOptions::default();
    let preview = renderer
        .render(PreviewKind::Text, b"hello worker", &options)
        .unwrap();
    let Preview::Text(text) = preview else {
        panic!("wrong preview kind");
    };
    assert_eq!(text.text, "hello worker");

    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="blue"/></svg>"#;
    let preview = renderer.render(PreviewKind::Svg, svg, &options).unwrap();
    assert!(matches!(preview, Preview::Image(_)));

    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .start_file("word/document.xml", SimpleFileOptions::default())
        .unwrap();
    writer
        .write_all(br#"<w:document><w:body><w:p><w:r><w:t>Worker DOCX</w:t></w:r></w:p></w:body></w:document>"#)
        .unwrap();
    let docx = writer.finish().unwrap().into_inner();
    let preview = renderer.render(PreviewKind::Docx, &docx, &options).unwrap();
    let Preview::Document(document) = preview else {
        panic!("wrong preview kind");
    };
    assert!(document
        .pages
        .iter()
        .flat_map(|page| &page.blocks)
        .any(|block| {
            matches!(block, DocumentBlock::Text(text) if text.contains("Worker DOCX"))
        }));
}

#[test]
fn worker_render_path_detects_and_returns_fallbacks() {
    let directory = TestDir::new();
    let path = directory.path().join("note.txt");
    std::fs::write(&path, b"from disk").unwrap();
    let preview = render_path(&worker(), &path, &PreviewOptions::default()).unwrap();
    let Preview::Text(text) = preview else {
        panic!("wrong preview kind");
    };
    assert_eq!(text.text, "from disk");

    let preview = worker()
        .render(
            PreviewKind::Unsupported,
            b"unknown",
            &PreviewOptions::default(),
        )
        .unwrap();
    assert!(matches!(preview, Preview::Unsupported(_)));
}

#[test]
fn worker_wall_timeout_and_response_cap_fail_closed() {
    let options = PreviewOptions {
        worker_timeout: Duration::ZERO,
        ..PreviewOptions::default()
    };
    assert!(matches!(
        worker().render(PreviewKind::Text, b"hello", &options),
        Err(PreviewError::WorkerTimeout)
    ));

    let options = PreviewOptions {
        max_worker_response_bytes: 8,
        ..PreviewOptions::default()
    };
    assert!(worker()
        .render(PreviewKind::Text, b"hello", &options)
        .is_err());
}

#[cfg(unix)]
#[test]
fn corrupt_worker_response_is_rejected() {
    use std::os::unix::fs::PermissionsExt;

    let directory = TestDir::new();
    let path = directory.path().join("fake-worker.sh");
    std::fs::write(&path, b"#!/bin/sh\nprintf 'not-bincode'\n").unwrap();
    let mut permissions = std::fs::metadata(&path).unwrap().permissions();
    permissions.set_mode(0o700);
    std::fs::set_permissions(&path, permissions).unwrap();
    assert!(ProcessRenderer::new(&path)
        .render(PreviewKind::Text, b"hello", &PreviewOptions::default())
        .is_err());
}
