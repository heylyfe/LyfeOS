//! Integration test for the Everything IPC client against a fake Everything
//! server window. This exercises the real window-message path: hidden reply
//! window thread, WM_COPYDATA request/reply, LIST2 parsing and cancellation.

mod common;

use std::time::{Duration, Instant};

use common::FakeServer;
use search_core::cancel::{CancelSource, CancelToken};
use search_core::providers::everything::EverythingClient;

#[test]
fn queries_a_fake_everything_and_parses_results() {
    let server = FakeServer::start();
    let client = EverythingClient::with_ipc_window(server.hwnd()).unwrap();
    assert!(client.available());
    let hits = client.query("report", 10, &CancelToken::never()).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].path, std::path::PathBuf::from(r"C:\fake\report.txt"));
    assert_eq!(hits[0].size, 42);
    assert!(!hits[0].is_dir);
    assert_eq!(hits[0].modified, Some(1_700_000_000));
}

#[test]
fn folders_are_reported_as_directories() {
    let server = FakeServer::start();
    let client = EverythingClient::with_ipc_window(server.hwnd()).unwrap();
    let hits = client.query("folder", 10, &CancelToken::never()).unwrap();
    assert_eq!(hits.len(), 1);
    assert!(hits[0].is_dir);
}

#[test]
fn cancellation_returns_quickly_even_if_the_server_is_slow() {
    let server = FakeServer::start();
    let client = EverythingClient::with_ipc_window(server.hwnd()).unwrap();
    let source = CancelSource::new();
    let token = source.token();
    let canceller = source.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(40));
        canceller.cancel();
    });
    let started = Instant::now();
    let result = client.query("slow", 10, &token);
    assert!(result.is_err(), "expected cancellation, got {result:?}");
    assert!(
        started.elapsed() < Duration::from_millis(240),
        "cancel took {:?}",
        started.elapsed()
    );
}

#[test]
fn unknown_queries_return_empty_lists() {
    let server = FakeServer::start();
    let client = EverythingClient::with_ipc_window(server.hwnd()).unwrap();
    let hits = client
        .query("nothing-matches", 10, &CancelToken::never())
        .unwrap();
    assert!(hits.is_empty());
}

#[test]
fn empty_query_does_not_touch_the_server() {
    let server = FakeServer::start();
    let client = EverythingClient::with_ipc_window(server.hwnd()).unwrap();
    let hits = client.query("   ", 10, &CancelToken::never()).unwrap();
    assert!(hits.is_empty());
}
