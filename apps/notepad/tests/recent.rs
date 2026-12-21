use notepad::editor::{App, Config};
use notepad::fake::FakeFs;
use notepad::recent::{RecentStore, MAX_RECENT_FILES};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[test]
fn recent_store_is_mru_deduplicated_bounded_and_persistent() {
    let fs = Arc::new(FakeFs::new());
    let mut store = RecentStore::new(fs.clone(), Path::new("/data"));
    for index in 0..25 {
        store
            .record(&PathBuf::from(format!("/file{index}.txt")))
            .unwrap();
    }
    let paths = store.paths().unwrap();
    assert_eq!(paths.len(), MAX_RECENT_FILES);
    assert_eq!(paths.first().unwrap(), &PathBuf::from("/file24.txt"));
    assert_eq!(paths.last().unwrap(), &PathBuf::from("/file5.txt"));
    store.record(Path::new("/file10.txt")).unwrap();
    let paths = store.paths().unwrap();
    assert_eq!(paths.first().unwrap(), &PathBuf::from("/file10.txt"));
    assert_eq!(
        paths
            .iter()
            .filter(|path| path.as_path() == Path::new("/file10.txt"))
            .count(),
        1
    );

    let mut reopened = RecentStore::new(fs, Path::new("/data"));
    assert_eq!(reopened.paths().unwrap(), paths);
    assert!(reopened.record(Path::new("relative.txt")).is_err());
}

#[test]
fn app_records_opens_and_open_recent_moves_the_entry_to_the_front() {
    let fs = Arc::new(FakeFs::new());
    fs.put_file_direct(Path::new("/a.txt"), b"a");
    fs.put_file_direct(Path::new("/b.txt"), b"b");
    let mut app = App::new(fs, Config::for_data_dir(PathBuf::from("/data")));
    app.open_file(Path::new("/a.txt")).unwrap();
    app.open_file(Path::new("/b.txt")).unwrap();
    assert_eq!(
        app.recent_files().unwrap(),
        vec![PathBuf::from("/b.txt"), PathBuf::from("/a.txt")]
    );
    let id = app.open_recent(1).unwrap();
    assert_eq!(
        app.tab(id).unwrap().path.as_deref(),
        Some(Path::new("/a.txt"))
    );
    assert_eq!(
        app.recent_files().unwrap(),
        vec![PathBuf::from("/a.txt"), PathBuf::from("/b.txt")]
    );
    assert!(app.open_recent(99).is_err());
}

#[test]
fn app_makes_relative_paths_absolute_before_recording_them() {
    let fs = Arc::new(FakeFs::new());
    let relative = Path::new("relative-recent.txt");
    let absolute = std::path::absolute(relative).unwrap();
    fs.put_file_direct(&absolute, b"relative");
    let mut app = App::new(fs, Config::for_data_dir(PathBuf::from("/data")));
    let id = app.open_file(relative).unwrap();
    assert_eq!(
        app.tab(id).unwrap().path.as_deref(),
        Some(absolute.as_path())
    );
    assert_eq!(app.recent_files().unwrap(), vec![absolute]);
}

#[test]
fn corrupt_recent_history_is_explicit_and_does_not_block_opening_a_file() {
    let fs = Arc::new(FakeFs::new());
    fs.put_file_direct(Path::new("/data/recent.json"), b"not json");
    fs.put_file_direct(Path::new("/a.txt"), b"a");
    let mut app = App::new(fs, Config::for_data_dir(PathBuf::from("/data")));
    let id = app.open_file(Path::new("/a.txt")).unwrap();
    let status = app.status_line(id).unwrap();
    assert!(
        status
            .message
            .as_deref()
            .is_some_and(|message| message.contains("recent history")),
        "{status:?}"
    );
    assert!(app.recent_files().is_err());
}
