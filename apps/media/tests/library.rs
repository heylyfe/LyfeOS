mod common;

use common::TestFolder;
use media::{MediaKind, MediaLibrary};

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
fn next_and_previous_stay_within_the_current_kind_and_wrap() {
    let folder = TestFolder::new();
    let first = folder.write("a.png", b"a");
    folder.write("b.mp3", b"b");
    let third = folder.write("c.jpg", b"c");
    folder.write("d.mp4", b"d");

    let library = MediaLibrary::open(&first).expect("open folder");
    let next = library.candidate(1).expect("next image");
    assert_eq!(library.items()[next].path(), third);
    let previous = MediaLibrary::open(&third)
        .expect("open second image")
        .candidate(-1)
        .expect("previous image");
    assert_eq!(previous, 0);
    let wrapped = MediaLibrary::open(&third)
        .expect("open second image")
        .candidate(1)
        .expect("wrapped image");
    assert_eq!(wrapped, 0);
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
