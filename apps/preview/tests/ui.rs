#![cfg(feature = "ui")]

mod common;

use common::TestDir;
use preview::{ExplorerEnvelope, ExplorerRequest, FileIdentity, PreviewApp, EXPLORER_IPC_VERSION};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

#[test]
fn versioned_open_renders_text_through_the_real_worker() {
    let directory = TestDir::new();
    let path = directory.path().join("hello.txt");
    std::fs::write(&path, "hello from the worker").unwrap();
    let file = FileIdentity::capture(&path).unwrap();
    let request = ExplorerEnvelope {
        version: EXPLORER_IPC_VERSION,
        request: ExplorerRequest::Open {
            request_id: 1,
            generation: 1,
            file,
        },
    };
    let (incoming_sender, incoming) = channel();
    let (outgoing, _outgoing_receiver) = channel();
    let mut app =
        PreviewApp::new(env!("CARGO_BIN_EXE_preview-worker"), incoming, outgoing).unwrap();
    incoming_sender
        .send(serde_json::to_string(&request).unwrap())
        .unwrap();
    let ctx = eframe::egui::Context::default();
    let deadline = Instant::now() + Duration::from_secs(10);
    while app.preview_format().is_none() && app.status().is_none() && Instant::now() < deadline {
        app.poll(&ctx);
        std::thread::sleep(Duration::from_millis(10));
    }
    app.poll(&ctx);
    assert_eq!(app.status(), None);
    assert_eq!(app.preview_format().as_deref(), Some("Text"));
    assert_eq!(app.generation(), 1);
    assert!(!app.is_loading());
}
