//! Against a small server on this PC, so no test needs the internet.

use ai_downloads::{
    model, size, speech, Failed, Item, Progress, Shelf, ENGINE, MODELS, SPEECH, VOICE_DETECTOR,
};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

/// What the server does with one request.
#[derive(Clone, Copy)]
enum Reply {
    Whole,
    /// Leaves after this many bytes.
    Breaks(usize),
    /// Knows no Range, and starts again.
    FromStart,
    Error,
}

type Asked = Arc<Mutex<Vec<Option<usize>>>>;

/// Serves `body` once for every reply, and notes where each one began.
fn server(body: Vec<u8>, replies: Vec<Reply>) -> (String, Asked) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/file", listener.local_addr().unwrap());
    let asked = Asked::default();
    let notes = asked.clone();
    std::thread::spawn(move || {
        for reply in replies {
            let (mut stream, _) = listener.accept().unwrap();
            let mut from = None;
            for line in BufReader::new(stream.try_clone().unwrap()).lines() {
                let line = line.unwrap().to_lowercase();
                if let Some(range) = line.strip_prefix("range: bytes=") {
                    from = range.trim_end_matches('-').parse().ok();
                }
                if line.is_empty() {
                    break;
                }
            }
            notes.lock().unwrap().push(from);
            let (status, rest) = match (reply, from) {
                (Reply::Error, _) => ("500 No", &[][..]),
                (Reply::FromStart, _) | (_, None) => ("200 OK", &body[..]),
                (_, Some(from)) => ("206 Partial Content", &body[from..]),
            };
            let length = rest.len();
            let sent = match reply {
                Reply::Breaks(after) => &rest[..after],
                _ => rest,
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(sent);
        }
    });
    (address, asked)
}

fn item(file: &'static str, url: String, body: &[u8]) -> Item {
    Item {
        id: "thing",
        file,
        url: url.leak(),
        bytes: body.len() as u64,
        sha256: format!("{:x}", Sha256::digest(body)).leak(),
        ..ENGINE
    }
}

fn body() -> Vec<u8> {
    (0..1_500_000_u32).map(|it| (it % 251) as u8).collect()
}

fn why(result: Result<std::path::PathBuf, Failed>) -> String {
    match result {
        Err(Failed::Because(why)) => why,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_broken_download_goes_on_where_it_was() {
    let folder = tempfile::tempdir().unwrap();
    let shelf = Shelf::at(folder.path().join("AI"));
    let (url, asked) = server(
        body(),
        vec![Reply::Breaks(600_000), Reply::Error, Reply::Whole],
    );
    let item = item("m.gguf", url, &body());
    let progress = Progress::default();
    assert!(why(shelf.download(&item, &progress)).contains("is kept"));
    let begun = shelf.begun(&item);
    assert!(begun > 0 && begun <= 600_000, "{begun}");
    assert_eq!(shelf.find(&item), None);
    assert!(why(shelf.download(&item, &progress)).contains("500"));
    assert_eq!(shelf.begun(&item), begun);
    let path = shelf.download(&item, &progress).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), body());
    assert_eq!(shelf.find(&item), Some(path.clone()));
    assert_eq!(progress.done.load(Ordering::Relaxed), item.bytes);
    let begun = Some(begun as usize);
    assert_eq!(*asked.lock().unwrap(), [None, begun, begun]);
    // It is here, so nobody is asked again.
    assert_eq!(shelf.download(&item, &progress), Ok(path));
    shelf.remove(&item).unwrap();
    assert_eq!((shelf.find(&item), shelf.begun(&item)), (None, 0));
    shelf.remove(&item).unwrap();
}

#[test]
fn a_server_that_starts_again_and_a_stop_do_not_spoil_the_file() {
    let folder = tempfile::tempdir().unwrap();
    let shelf = Shelf::at(folder.path());
    let (url, _) = server(
        body(),
        vec![Reply::Whole, Reply::Breaks(9_000), Reply::FromStart],
    );
    let item = item("m.gguf", url, &body());
    let stopped = Progress::default();
    stopped.stop.store(true, Ordering::Relaxed);
    assert_eq!(shelf.download(&item, &stopped), Err(Failed::Stopped));
    why(shelf.download(&item, &Progress::default()));
    assert!(shelf.begun(&item) > 0);
    let path = shelf.download(&item, &Progress::default()).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), body());
}

#[test]
fn another_file_is_never_kept() {
    let folder = tempfile::tempdir().unwrap();
    let shelf = Shelf::at(folder.path());
    let mut other = body();
    other[700_000] ^= 1;
    let (url, _) = server(other, vec![Reply::Whole]);
    let item = item("m.gguf", url, &body());
    assert!(why(shelf.download(&item, &Progress::default())).contains("deleted"));
    assert_eq!((shelf.find(&item), shelf.begun(&item)), (None, 0));
}

fn archive(files: &[&str]) -> Vec<u8> {
    let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for file in files {
        let plain = zip::write::SimpleFileOptions::default();
        archive.start_file(*file, plain).unwrap();
        archive.write_all(file.as_bytes()).unwrap();
    }
    archive.finish().unwrap().into_inner()
}

#[test]
fn an_engine_is_unpacked_and_nothing_leaves_its_folder() {
    let folder = tempfile::tempdir().unwrap();
    let shelf = Shelf::at(folder.path().join("AI"));
    let good = archive(&["llama-server.exe", "llama.dll"]);
    let (url, _) = server(good.clone(), vec![Reply::Whole]);
    let engine = item("e.zip", url, &good);
    let server_path = shelf.download(&engine, &Progress::default()).unwrap();
    assert!(server_path.ends_with("thing/llama-server.exe"));
    assert!(server_path.with_file_name("llama.dll").is_file());
    assert_eq!(shelf.begun(&engine), 0);
    shelf.remove(&engine).unwrap();
    assert_eq!(std::fs::read_dir(shelf.folder()).unwrap().count(), 0);

    for name in ["../out.exe", "..\\out.exe", "a/b.exe", "C:out.exe"] {
        let bad = archive(&["llama-server.exe", name]);
        let (url, _) = server(bad.clone(), vec![Reply::Whole]);
        let engine = item("e.zip", url, &bad);
        let said = why(shelf.download(&engine, &Progress::default()));
        assert!(said.contains("unexpected file"), "{said}");
        assert_eq!(shelf.find(&engine), None);
        assert!(!folder.path().join("out.exe").exists());
        shelf.remove(&engine).unwrap();
    }
}

#[test]
fn a_full_disk_is_said_before_the_download() {
    let folder = tempfile::tempdir().unwrap();
    let shelf = Shelf::at(folder.path());
    let mut huge = item("m.gguf", "http://127.0.0.1:1/".into(), b"");
    huge.bytes = u64::MAX / 8;
    let said = why(shelf.download(&huge, &Progress::default()));
    assert!(said.starts_with("It needs"), "{said}");
}

#[test]
fn every_real_file_is_pinned_to_one_version() {
    let all = [&ENGINE, &VOICE_DETECTOR];
    for item in all.into_iter().chain(&MODELS).chain(&SPEECH) {
        assert!(item.url.starts_with("https://"), "{}", item.id);
        assert!(item.url.ends_with(item.file), "{}", item.id);
        assert!(!item.url.contains("/main/"), "{}", item.id);
        assert_eq!(item.sha256.len(), 64, "{}", item.id);
        // What it hears with is never what it thinks with.
        assert_eq!(model(item.id) == item, MODELS.contains(item));
        assert_eq!(speech(item.id) == Some(item), SPEECH.contains(item));
    }
    assert_eq!(model("nonsense").id, "lfm3-1.7b");
    assert_eq!(size(1_099_627_808), "1.1 GB");
    assert_eq!(size(396_705_472), "397 MB");
}

/// `cargo test -- --ignored`: the real engine and the smallest model, 430 MB.
#[test]
#[ignore = "downloads 430 MB"]
fn the_real_files_come_and_are_right() {
    let folder = tempfile::tempdir().unwrap();
    let shelf = Shelf::at(folder.path());
    for item in [&ENGINE, model("qwen3-0.6b")] {
        shelf.download(item, &Progress::default()).unwrap();
    }
}
