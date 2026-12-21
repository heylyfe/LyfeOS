mod common;

use common::TestFolder;
use media::{MediaKind, MediaLibrary, Repeat};

#[test]
fn scans_only_supported_files_and_sorts_names_case_insensitively() {
    let folder = TestFolder::new();
    let first = folder.write("a.png", b"a");
    folder.write("B.mp3", b"b");
    folder.write("c.jpg", b"c");
    folder.write("d.mp4", b"d");
    folder.write("notes.txt", b"ignored");
    std::fs::create_dir(folder.path().join("nested.png")).expect("create nested directory");

    let library = MediaLibrary::open(&first).expect("open folder");
    assert_eq!(library.items().len(), 4);
    assert_eq!(library.current().path(), first);
    assert_eq!(library.current().kind(), MediaKind::Image);
    assert_eq!(library.items()[1].name(), "B.mp3");
}

#[test]
fn playlist_wraps_and_repeat_controls_change_navigation() {
    let folder = TestFolder::new();
    let first = folder.write("a.png", b"a");
    folder.write("b.mp3", b"b");
    folder.write("c.jpg", b"c");
    let last = folder.write("d.mp4", b"d");

    let library = MediaLibrary::open(&first).expect("open folder");
    assert_eq!(library.candidate(1), Some(1));
    let mut library = MediaLibrary::open(&last).expect("open last item");
    assert_eq!(library.candidate(1), Some(0));
    assert_eq!(library.cycle_repeat(), Repeat::One);
    assert_eq!(library.candidate(1), Some(3));
    assert_eq!(library.cycle_repeat(), Repeat::Off);
    assert_eq!(library.candidate(1), None);
    let mut first_library = MediaLibrary::open(&first).expect("open first item");
    first_library.cycle_repeat();
    first_library.cycle_repeat();
    assert_eq!(first_library.candidate(-1), None);
}

#[test]
fn queue_and_deterministic_shuffle_preserve_the_current_item() {
    let folder = TestFolder::new();
    let first = folder.write("a.png", b"a");
    folder.write("b.mp3", b"b");
    folder.write("c.jpg", b"c");
    folder.write("d.mp4", b"d");
    let mut library = MediaLibrary::open(&first).expect("open folder");
    library.enqueue(2).expect("queue third item");
    assert_eq!(library.candidate(1), Some(2));
    assert_eq!(library.queue_len(), 1);
    library.clear_queue();
    assert_eq!(library.queue_len(), 0);

    let mut other = MediaLibrary::open(&first).expect("open second library");
    library.set_shuffle(true, 42);
    other.set_shuffle(true, 42);
    assert_eq!(library.order(), other.order());
    assert_eq!(library.current().path(), first);
    assert!(library.shuffled());
    library.set_shuffle(false, 42);
    assert_eq!(library.order(), &[0, 1, 2, 3]);
}

#[test]
fn directory_open_selects_the_first_item_and_empty_folders_fail() {
    let folder = TestFolder::new();
    assert!(MediaLibrary::open(folder.path()).is_err());
    folder.write("b.mp3", b"b");
    folder.write("a.png", b"a");
    let library = MediaLibrary::open(folder.path()).expect("open directory");
    assert_eq!(library.current().name(), "a.png");
}

#[cfg(windows)]
#[test]
fn device_and_unc_paths_are_rejected() {
    let folder = TestFolder::new();
    let path = folder.write("a.png", b"a");
    let canonical = std::fs::canonicalize(&path).expect("canonical path");
    let device = std::path::PathBuf::from(format!(r"\\.\{}", canonical.display()));
    assert!(MediaLibrary::open(&device)
        .expect_err("device path")
        .to_string()
        .contains("local disk"));
    let unc = std::path::PathBuf::from(format!(r"\\localhost\{}", canonical.display()));
    assert!(MediaLibrary::open(&unc).is_err());
}

#[test]
fn unsupported_files_fail_clearly() {
    let folder = TestFolder::new();
    let path = folder.write("notes.txt", b"notes");
    assert!(MediaLibrary::open(&path).is_err());
    assert!(MediaLibrary::open(&folder.path().join("missing.png")).is_err());
}
