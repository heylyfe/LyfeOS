use recovery::snapshot::{list, places, restore, take};
use std::fs;
use std::path::Path;

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn a_snapshot_brings_everything_back_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let at = |path: &str| dir.path().join(path);
    let places = places(&at("roaming"), &at("local"), &at("me"));
    let root = at("snapshots");
    let mut quiet = |_: &Path| {};

    assert!(list(&root).unwrap().is_empty());
    // A new PC has nothing yet, and restoring there takes a snapshot first.
    assert_eq!(take(&places, &root, "1", &mut quiet).unwrap().files, 0);

    put(&at("roaming/LyfeOS/Daily/clock.json"), "one");
    put(
        &at("roaming/LyfeOS/Notepad/vault-cache/x/index.json"),
        "cache",
    );
    put(&at("local/LyfeOS/Settings/config.json"), "{}");
    put(&at("local/LyfeOS/storage/big.snap"), "rebuilt");
    put(&at("me/Documents/LyfeOS Notes/Inbox/é.md"), "note");
    let first = take(&places, &root, "2026-01-01 10.00", &mut quiet).unwrap();
    assert_eq!((first.files, first.bytes), (3, 9));
    assert!(take(&places, &root, "2026-01-01 10.00", &mut quiet).is_err());

    put(&at("roaming/LyfeOS/Daily/clock.json"), "two");
    put(&at("roaming/LyfeOS/Daily/new.json"), "new");
    fs::remove_file(at("me/Documents/LyfeOS Notes/Inbox/é.md")).unwrap();
    put(&at("local/Clipboard/history.json"), "copied");
    take(&places, &root, "2026-01-02 10.00", &mut quiet).unwrap();
    put(&root.join("2026-01-03 10.00.part/snapshot.json"), "{}");
    let names: Vec<_> = list(&root).unwrap().into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["2026-01-02 10.00", "2026-01-01 10.00", "1"]);

    restore(&places, &root, &first.name, &mut quiet).unwrap();
    let read = |path: &str| fs::read_to_string(at(path)).ok();
    assert_eq!(
        read("roaming/LyfeOS/Daily/clock.json").as_deref(),
        Some("one")
    );
    assert_eq!(read("roaming/LyfeOS/Daily/new.json"), None);
    assert_eq!(
        read("me/Documents/LyfeOS Notes/Inbox/é.md").as_deref(),
        Some("note")
    );
    // Not in that snapshot, so not touched.
    assert_eq!(
        read("local/Clipboard/history.json").as_deref(),
        Some("copied")
    );
    // Nothing of the swap is left beside the real folders.
    assert_eq!(fs::read_dir(at("roaming")).unwrap().count(), 1);

    assert!(restore(&places, &root, "2026-01-03 10.00", &mut quiet).is_err());
}

#[test]
fn a_restore_that_fails_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let at = |path: &str| dir.path().join(path);
    let mut places = places(&at("roaming"), &at("local"), &at("me"));
    let mut quiet = |_: &Path| {};
    put(&at("roaming/LyfeOS/a"), "old");
    put(&at("local/Clipboard/b"), "old");
    take(&places, &at("snapshots"), "s", &mut quiet).unwrap();
    put(&at("roaming/LyfeOS/a"), "now");
    // The second folder has nowhere to go.
    put(&at("blocked"), "a file, not a folder");
    places[2].path = at("blocked/Clipboard");
    assert!(restore(&places, &at("snapshots"), "s", &mut quiet).is_err());
    assert_eq!(fs::read_to_string(at("roaming/LyfeOS/a")).unwrap(), "now");
    assert_eq!(fs::read_dir(at("roaming")).unwrap().count(), 1);

    // Same when a later folder fails after the first one was already swapped:
    // the second use of one folder finds the first one's old copy in the way.
    places[2].path = at("roaming/LyfeOS");
    assert!(restore(&places, &at("snapshots"), "s", &mut quiet).is_err());
    assert_eq!(fs::read_to_string(at("roaming/LyfeOS/a")).unwrap(), "now");
    assert_eq!(fs::read_dir(at("roaming")).unwrap().count(), 1);
}
