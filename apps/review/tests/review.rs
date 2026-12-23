use review::diff::{new_file, rows, Kind, Row};
use review::git::{find_git, Changes, File, Repo, Scope, State};
use review::notes::{Comment, Notes, Store};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

fn git(folder: &Path, args: &[&str]) {
    let done = Command::new("git")
        .args([
            "-c",
            "user.name=a",
            "-c",
            "user.email=a@b.c",
            "-c",
            "commit.gpgSign=false",
        ])
        .arg("-C")
        .arg(folder)
        .args(args)
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
}

fn write(folder: &Path, path: &str, content: impl AsRef<[u8]>) {
    let path = folder.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// A folder with one commit on `main`.
fn folder() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    let at = folder.path();
    git(at, &["init", "-q", "-b", "main"]);
    write(at, "a.rs", "fn main() {\n    one();\n}\n");
    write(at, "gone.txt", "x\n");
    write(at, "old name.txt", "1\n2\n3\n4\n5\n6\n");
    write(at, "picture.png", b"\x89PNG\0\0one");
    git(at, &["add", "."]);
    git(at, &["commit", "-qm", "first"]);
    folder
}

fn open(folder: &Path) -> Repo {
    Repo::open(&find_git().unwrap(), folder).unwrap()
}

fn find<'a>(changes: &'a Changes, path: &str) -> &'a File {
    let file = changes.files.iter().find(|file| file.path == path);
    file.unwrap_or_else(|| panic!("no {path} in {changes:?}"))
}

/// Every file in a folder with its content.
fn snapshot(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut all = BTreeMap::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() && !path.is_symlink() {
            all.extend(snapshot(&path));
        } else {
            all.insert(
                path.display().to_string(),
                fs::read(&path).unwrap_or_default(),
            );
        }
    }
    all
}

#[test]
fn each_kind_of_change_is_found_and_nothing_is_written() {
    let folder = folder();
    let at = folder.path();
    write(at, "a.rs", "fn main() {\n    two();\n    three();\n}\n");
    fs::remove_file(at.join("gone.txt")).unwrap();
    git(at, &["mv", "old name.txt", "é [new].txt"]);
    write(at, "picture.png", b"\x89PNG\0\0two");
    write(at, "sub/fresh.txt", "hello\r\nyou");
    write(at, "empty.txt", "");
    write(at, ".gitignore", "secret\n");
    write(at, "secret", "no");
    git(at, &["init", "-q", "own"]);
    let before = snapshot(at);

    let repo = open(&at.join("sub"));
    assert_eq!(
        repo.root().canonicalize().unwrap(),
        at.canonicalize().unwrap()
    );
    assert_eq!(repo.branch.as_deref(), Some("main"));
    let changes = repo.changes(Scope::Open).unwrap();
    let read = |path: &str| repo.read(&changes.base, find(&changes, path)).unwrap();

    let changed = find(&changes, "a.rs");
    assert_eq!(
        (changed.state, changed.count),
        (State::Changed, Some((2, 1)))
    );
    let expected = [
        (Kind::Part, 1, ""),
        (Kind::Same, 1, "fn main() {"),
        (Kind::Removed, 2, "    one();"),
        (Kind::Added, 2, "    two();"),
        (Kind::Added, 3, "    three();"),
        (Kind::Same, 4, "}"),
    ];
    assert_eq!(
        read("a.rs"),
        expected.map(|(kind, line, text)| Row::new(kind, line, text))
    );
    assert_eq!(find(&changes, "gone.txt").state, State::Deleted);
    assert_eq!(read("gone.txt")[1], Row::new(Kind::Removed, 1, "x"));
    let moved = find(&changes, "é [new].txt");
    assert_eq!((moved.state, moved.count), (State::Moved, Some((0, 0))));
    assert_eq!(moved.before.as_deref(), Some("old name.txt"));
    assert_eq!(read("é [new].txt")[0].kind, Kind::Remark);
    assert_eq!(find(&changes, "picture.png").count, None);
    assert_eq!(
        read("picture.png"),
        [Row::new(Kind::Remark, 0, "This is not a text file.")]
    );
    let fresh = [
        Row::new(Kind::Added, 1, "hello"),
        Row::new(Kind::Added, 2, "you"),
    ];
    assert_eq!(read("sub/fresh.txt"), fresh);
    assert_eq!(read("empty.txt")[0].text, "This file is empty.");
    assert!(read("own/")[0].text.contains("its own Git"));
    assert_eq!(changes.files.len(), 8, "{changes:?}");
    assert_eq!(snapshot(at), before);
}

/// Puts a program in these settings of a folder, and checks that reading the
/// folder never starts it, although a plain `git diff` does.
fn never_runs(settings: &[&str], attributes: &str) {
    let folder = folder();
    let at = folder.path();
    let mark = tempfile::tempdir().unwrap();
    let ran = mark.path().join("ran");
    let tool = mark.path().join("tool.sh");
    let script = format!(
        "#!/bin/sh\necho \"$*\" >> {}\ncat\n",
        ran.display().to_string().replace('\\', "/")
    );
    fs::write(&tool, script).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::{symlink, PermissionsExt};
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        symlink("/etc/passwd", at.join("link.txt")).unwrap();
    }
    // Git for Windows starts scripts too, by a path with forward slashes.
    let tool = tool.to_str().unwrap().replace('\\', "/");
    for name in settings {
        git(at, &["config", name, &tool]);
    }
    write(at, ".gitattributes", attributes);
    write(at, "a.rs", "fn other() {}\n");
    write(at, "gone.txt", "changed\n");
    write(at, "fresh.rs", "new\n");

    let repo = open(at);
    let changes = repo.changes(Scope::Open).unwrap();
    for file in &changes.files {
        let rows = repo.read(&changes.base, file).unwrap();
        assert!(!rows.iter().any(|row| row.text.contains("root:")));
    }
    let rows = repo.read(&changes.base, find(&changes, "a.rs")).unwrap();
    assert_eq!(rows.len(), 5, "{rows:?}");
    assert!(
        !ran.exists(),
        "it ran: {}",
        fs::read_to_string(&ran).unwrap()
    );

    // Without this the test could pass for another reason. Some build machines
    // have a careful Git that runs none of these for anyone; CI has a plain one.
    let plain = Command::new("git").arg("-C").arg(at).arg("diff").output();
    if !ran.exists() {
        let ci = std::env::var_os("CI").is_some();
        assert!(!ci, "a plain Git did not run it: {plain:?}");
        eprintln!("NOT PROVEN for {settings:?}: this Git never runs it");
    }
}

#[test]
fn a_folder_cannot_start_a_diff_tool() {
    never_runs(&["diff.external"], "");
}

#[test]
fn a_folder_cannot_start_a_text_converter() {
    never_runs(&["diff.evil.textconv"], "* diff=evil\n");
}

#[test]
fn a_folder_cannot_start_a_file_watcher() {
    never_runs(&["core.fsmonitor"], "");
}

#[test]
fn a_folder_cannot_start_a_filter() {
    never_runs(
        &["filter.evil.clean", "filter.e=v.i.clean"],
        "*.rs filter=evil\n*.txt filter=e=v.i\n",
    );
}

#[test]
fn a_branch_is_compared_with_the_trunk_it_left_last() {
    let folder = folder();
    let at = folder.path();
    assert!(open(at)
        .changes(Scope::Branch)
        .unwrap_err()
        .contains("no main branch"));
    git(at, &["checkout", "-qb", "team/main"]);
    write(at, "team.txt", "t\n");
    git(at, &["add", "."]);
    git(at, &["commit", "-qm", "team"]);
    git(at, &["checkout", "-qb", "feature"]);
    write(at, "mine.txt", "m\n");
    git(at, &["add", "."]);
    git(at, &["commit", "-qm", "mine"]);
    write(at, "open.txt", "o\n");
    let changes = open(at).changes(Scope::Branch).unwrap();
    assert_eq!(changes.since, "team/main");
    let names: Vec<&str> = changes
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(names, ["mine.txt", "open.txt"]);
}

#[test]
fn a_folder_without_commits_or_git_is_explained() {
    let folder = tempfile::tempdir().unwrap();
    let error = Repo::open(&find_git().unwrap(), folder.path()).unwrap_err();
    assert_eq!(error, "this folder does not use Git");
    assert!(Repo::open(&find_git().unwrap(), &folder.path().join("no")).is_err());
    git(folder.path(), &["init", "-q"]);
    write(folder.path(), "a", "1\n");
    git(folder.path(), &["add", "."]);
    let changes = open(folder.path()).changes(Scope::Open).unwrap();
    assert_eq!(find(&changes, "a").count, Some((1, 0)));
}

#[test]
fn large_files_and_hidden_characters_are_shown_safely() {
    let folder = folder();
    let at = folder.path();
    write(at, "a.rs", "let x = 1;\n".repeat(600_000));
    write(at, "new.txt", "y\n".repeat(3_000_000));
    let repo = open(at);
    let changes = repo.changes(Scope::Open).unwrap();
    for path in ["a.rs", "new.txt"] {
        let rows = repo.read(&changes.base, find(&changes, path)).unwrap();
        assert!(rows.len() <= 20_001);
        assert!(rows.last().unwrap().text.contains("too long"));
    }
    assert_eq!(
        new_file("a\u{202e}b\tc\x07".as_bytes(), false)[0].text,
        "a⟨202E⟩b  c⟨7⟩"
    );
    assert_eq!(
        new_file("w".repeat(5_000).as_bytes(), false)[0]
            .text
            .chars()
            .count(),
        1_001
    );
    // Removed and added lines that look like headers.
    let patch = b"--- a/q\n+++ b/q\n@@ -1,2 +1 @@ fn f()\n--- old\n-@@ -9 +9 @@\n+++ new\n\\ No newline at end of file\n";
    let kinds: Vec<Kind> = rows(patch, false).iter().map(|row| row.kind).collect();
    assert_eq!(
        kinds,
        [Kind::Part, Kind::Removed, Kind::Removed, Kind::Added]
    );
}

#[test]
fn ticks_go_when_the_file_changes_and_comments_follow_their_line() {
    let folder = folder();
    let at = folder.path();
    write(at, "a.rs", "fn main() {\n    two();\n}\n");
    let kept = tempfile::tempdir().unwrap();
    let store = Store::new(kept.path().join("Review"));
    let repo = open(at);
    let mut notes = store.load(repo.root()).unwrap();
    let changes = repo.changes(Scope::Open).unwrap();
    let file = find(&changes, "a.rs");
    notes.tick(file, true);
    notes.comments.push(Comment {
        path: "a.rs".into(),
        line: 2,
        removed: false,
        text: "    two();".into(),
        words: "Why two?".into(),
    });
    store.save(&mut notes).unwrap();
    let notes = store.load(repo.root()).unwrap();
    assert!(notes.is_ticked(file));
    assert_eq!(store.recent(), [repo.root().to_string_lossy()]);
    assert_eq!(
        notes.text("lyfeos", repo.branch.as_deref()),
        "Review of lyfeos, branch main\n\na.rs:2\n> two();\nWhy two?\n"
    );

    write(at, "a.rs", "// new\nfn main() {\n    two();\n}\n");
    let changes = repo.changes(Scope::Open).unwrap();
    let file = find(&changes, "a.rs");
    assert!(!notes.is_ticked(file));
    let rows = notes.among("a.rs", &repo.read(&changes.base, file).unwrap());
    let place = rows
        .iter()
        .position(|row| row.kind == Kind::Comment(0))
        .unwrap();
    assert_eq!(
        (rows[place - 1].line, rows[place - 1].text.as_str()),
        (3, "    two();")
    );

    write(at, "a.rs", "fn main() {}\n");
    let changes = repo.changes(Scope::Open).unwrap();
    let rows = repo.read(&changes.base, find(&changes, "a.rs")).unwrap();
    assert_eq!(notes.among("a.rs", &rows)[0].kind, Kind::Comment(0));
    assert_eq!(notes.among("b.rs", &rows), rows);
    assert_eq!(Notes::default().among("a.rs", &rows), rows);
}
