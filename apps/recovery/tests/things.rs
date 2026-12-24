use recovery::snapshot::places;
use recovery::things::{find, is_complete, measure, pack, put_back, Folder, Watch, APPS, OTHERS};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn folder(name: &str, path: &Path) -> Folder {
    Folder {
        name: name.into(),
        path: path.into(),
    }
}

#[test]
fn everything_moves_to_a_new_pc_and_nothing_there_is_lost() {
    let dir = tempfile::tempdir().unwrap();
    let at = |path: &str| dir.path().join(path);
    let old = places(&at("old/roaming"), &at("old/local"), &at("old/me"));
    put(&at("old/roaming/LyfeOS/Daily/clock.json"), "alarm");
    put(&at("old/me/Documents/LyfeOS Notes/a.md"), "note");
    put(&at("old/me/Documents/cv.txt"), "old cv");
    put(&at("old/me/Documents/deep/é.txt"), "deep");
    put(&at("old/me/Documents/desktop.ini"), "names");
    put(&at("old/games/save.dat"), "level 9");
    let documents = folder("Documents", &at("old/me/Documents"));
    let skip = [at("old/me/Documents/LyfeOS Notes")];
    let stop = AtomicBool::new(false);
    let size = measure(&documents.path, &skip, &stop);
    assert_eq!((size.files, size.bytes), (2, 10));

    let mut watch = Watch {
        stop: &stop,
        progress: &mut |_, _| {},
    };
    let folders = [documents, folder("games", &at("old/games"))];
    let mut list = |path: &Path| fs::write(path, "{}");
    fs::create_dir_all(at("usb")).unwrap();
    let (copy, report) = pack(
        &old,
        &folders,
        &at("usb"),
        "2026-12-24",
        &mut list,
        &mut watch,
    )
    .unwrap();
    assert_eq!((report.copied.files, report.problems.len()), (5, 0));
    assert!(copy.join(APPS).is_file());
    assert!(
        !copy.join("Folders/Documents/LyfeOS Notes").exists(),
        "once is enough"
    );
    assert_eq!(find(&at("usb")), std::slice::from_ref(&copy));

    let new = places(&at("new/roaming"), &at("new/local"), &at("new/me"));
    put(&at("new/me/Documents/cv.txt"), "new cv");
    put(&at("new/roaming/LyfeOS/Daily/clock.json"), "fresh");
    let home = [folder("Documents", &at("new/me/Documents"))];
    let mut back = |when: &str| {
        let documents = at("new/me/Documents");
        put_back(
            &copy,
            &new,
            &home,
            &documents,
            &at("snaps"),
            when,
            &mut watch,
        )
        .unwrap()
    };
    assert_eq!(back("1").copied.files, 3);
    let read = |path: &str| fs::read_to_string(at(path)).unwrap();
    assert_eq!(read("new/roaming/LyfeOS/Daily/clock.json"), "alarm");
    assert_eq!(read("new/me/Documents/LyfeOS Notes/a.md"), "note");
    assert_eq!(read("new/me/Documents/cv.txt"), "new cv");
    assert_eq!(read("new/me/Documents/cv (old PC).txt"), "old cv");
    assert_eq!(read("new/me/Documents/deep/é.txt"), "deep");
    assert_eq!(
        read(&format!("new/me/Documents/{OTHERS}/games/save.dat")),
        "level 9"
    );
    assert_eq!(
        read("snaps/1 before restore/Roaming/Daily/clock.json"),
        "fresh"
    );
    // Pressing it twice makes no second copies.
    let again = back("2");
    assert_eq!((again.copied.files, again.same), (0, 3));
}

#[test]
fn a_stopped_copy_is_never_offered_and_a_missing_folder_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let at = |path: &str| dir.path().join(path);
    fs::create_dir_all(at("usb")).unwrap();
    put(&at("me/a.txt"), "a");
    let stop = AtomicBool::new(false);
    let mut quiet = |_: &Path, _: u64| {};
    let mut watch = Watch {
        stop: &stop,
        progress: &mut quiet,
    };
    let mut no_winget = |_: &Path| Err(io::Error::other("no WinGet"));
    let gone = [folder("Gone", &at("nowhere"))];
    let (copy, report) = pack(&[], &gone, &at("usb"), "1", &mut no_winget, &mut watch).unwrap();
    assert_eq!(report.problems.len(), 2);
    let words = fs::read_to_string(copy.join("Not copied.txt")).unwrap();
    assert!(
        words.contains("no WinGet") && words.contains("nowhere"),
        "{words}"
    );

    stop.store(true, Ordering::Relaxed);
    let mine = [folder("me", &at("me"))];
    assert!(pack(&[], &mine, &at("usb"), "2", &mut no_winget, &mut watch).is_err());
    assert!(!is_complete(&at("usb/LyfeOS things 2")));
    assert_eq!(find(&at("usb")), [copy]);
}
