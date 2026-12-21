use notepad::fake::FakeFs;
use notepad::vault::inbox::{is_inbox_path, INBOX_DIR};
use notepad::vault::Vault;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn open_vault() -> (Arc<FakeFs>, Vault) {
    let fs = Arc::new(FakeFs::new());
    let vault =
        Vault::open(fs.clone(), Path::new("/vault"), Path::new("/cache")).expect("open vault");
    (fs, vault)
}

#[test]
fn pr86_inbox_notes_are_marked_in_quick_switch() {
    let (fs, mut vault) = open_vault();
    let rel = "Inbox/2024-02-29-clipboard-7-hello-world.md";
    fs.put_file_direct(
        &Path::new("/vault").join(rel),
        b"---\ntitle: \"Clipped\"\n---\n\nhello",
    );
    fs.put_file_direct(Path::new("/vault/Other.md"), b"# Clipped");
    vault.rebuild_index().unwrap();
    let picks = vault.quick_switch("Clipped");
    let inbox = picks.iter().find(|pick| pick.rel_path == rel).unwrap();
    assert!(inbox.is_inbox);
    assert!(picks
        .iter()
        .find(|pick| pick.rel_path == "Other.md")
        .is_some_and(|pick| !pick.is_inbox));
    assert!(is_inbox_path(rel));
    assert!(!is_inbox_path("Inbox.md"));
    assert!(!is_inbox_path("Other/Inbox/note.md"));
    assert_eq!(INBOX_DIR, "Inbox");
}

#[test]
fn inbox_refresh_indexes_external_add_edit_and_delete() {
    let (fs, mut vault) = open_vault();
    let external = PathBuf::from("/vault/Inbox/2024-02-29-clipboard-7-external.md");
    fs.put_file_direct(&external, b"# External\n\nfirst");
    assert!(vault.quick_switch("external").is_empty());
    assert_eq!(vault.refresh_inbox().unwrap(), 1);
    assert_eq!(
        vault.quick_switch("external")[0].rel_path,
        "Inbox/2024-02-29-clipboard-7-external.md"
    );
    assert!(vault.quick_switch("external")[0].is_inbox);

    fs.put_file_direct(&external, b"# External\n\nreplacementkeyword");
    assert_eq!(vault.refresh_inbox().unwrap(), 1);
    assert_eq!(vault.search("replacementkeyword").unwrap().len(), 1);
    assert!(vault.search("first").unwrap().is_empty());

    fs.delete_direct(&external);
    assert_eq!(vault.refresh_inbox().unwrap(), 1);
    assert!(vault.quick_switch("external").is_empty());
}
