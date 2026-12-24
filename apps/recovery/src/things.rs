//! Everything a person wants to take to a new Windows, in one folder on another
//! drive: a snapshot of LyfeOS, their own folders, and the list of their apps.
//! Plain files, so any PC can read them. Putting back never overwrites a file.

use crate::snapshot::{self, Place};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const PREFIX: &str = "LyfeOS things ";
/// Written last, so a copy that was cut off is known.
const DONE: &str = "things.json";
const FOLDERS: &str = "Folders";
const PROBLEMS: &str = "Not copied.txt";
const PART: &str = ".lyfeos-part";
/// Folders this app does not know go here, inside Documents.
pub const OTHERS: &str = "From my old PC";
/// WinGet's list. Packages opens it.
pub const APPS: &str = "Apps.json";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    /// Its name in the copy, such as `Documents`.
    pub name: String,
    pub path: PathBuf,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub files: u64,
    pub bytes: u64,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub copied: Size,
    /// Files that were there already, the same.
    pub same: u64,
    /// Files that only OneDrive has. They come back when the person signs in.
    pub online: u64,
    pub problems: Vec<String>,
}

/// What a long copy tells and is told.
pub struct Watch<'a> {
    pub stop: &'a AtomicBool,
    pub progress: &'a mut dyn FnMut(&Path, u64),
}

impl Watch<'_> {
    fn go_on(&self) -> io::Result<()> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "you stopped it"));
        }
        Ok(())
    }
}

/// How much a copy of this folder would take. What cannot be read counts as
/// nothing here, and is named when it is copied.
pub fn measure(folder: &Path, skip: &[PathBuf], stop: &AtomicBool) -> Size {
    let mut size = Size::default();
    let mut left = vec![folder.to_path_buf()];
    while let Some(folder) = left.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            if stop.load(Ordering::Relaxed) {
                return size;
            }
            let (path, kind) = (entry.path(), entry.file_type());
            if leaves_out(&path, skip) {
                continue;
            }
            match (kind, entry.metadata()) {
                (Ok(kind), _) if kind.is_dir() => left.push(path),
                (Ok(kind), Ok(about)) if kind.is_file() && !only_online(&about) => {
                    size.files += 1;
                    size.bytes += about.len();
                }
                _ => {}
            }
        }
    }
    size
}

/// Copies LyfeOS's own places and the folders into a new folder in `to`, and
/// returns that folder. `list_apps` writes WinGet's list to the path it gets.
pub fn pack(
    places: &[Place],
    folders: &[Folder],
    to: &Path,
    when: &str,
    list_apps: &mut dyn FnMut(&Path) -> io::Result<()>,
    watch: &mut Watch,
) -> io::Result<(PathBuf, Report)> {
    let name = format!("{PREFIX}{when}");
    let lyfeos = snapshot::take(places, to, &name, &mut |path| (watch.progress)(path, 0))?;
    let target = to.join(name);
    let mut report = Report {
        copied: Size {
            files: lyfeos.files,
            bytes: lyfeos.bytes,
        },
        ..Report::default()
    };
    if let Err(error) = list_apps(&target.join(APPS)) {
        report
            .problems
            .push(format!("The list of your apps: {error}"));
    }
    // The snapshot has these already, and the copy must not hold itself.
    let mut skip: Vec<PathBuf> = places.iter().map(|place| place.path.clone()).collect();
    skip.push(target.clone());
    for folder in folders {
        let to = target.join(FOLDERS).join(&folder.name);
        copy_new(&folder.path, &to, &skip, &mut report, watch)?;
    }
    if !report.problems.is_empty() {
        fs::write(target.join(PROBLEMS), report.problems.join("\r\n"))?;
    }
    fs::write(target.join(DONE), serde_json::to_vec(&report.copied)?)?;
    Ok((target, report))
}

/// Finished copies in this folder or drive, the newest first.
pub fn find(root: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(root).into_iter().flatten().flatten();
    let mut found: Vec<PathBuf> = entries
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(PREFIX))
        .map(|entry| entry.path())
        .filter(|path| is_complete(path))
        .collect();
    found.sort_by(|left, right| right.cmp(left));
    found
}

/// How much there is in a finished copy.
pub fn read_size(copy: &Path) -> Option<Size> {
    serde_json::from_slice(&fs::read(copy.join(DONE)).ok()?).ok()
}

/// The names of the person's folders in a copy.
pub fn folders(copy: &Path) -> Vec<String> {
    let entries = fs::read_dir(copy.join(FOLDERS))
        .into_iter()
        .flatten()
        .flatten();
    let mut names: Vec<String> = entries
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

pub fn is_complete(copy: &Path) -> bool {
    copy.join(DONE).is_file()
}

/// Puts a copy back. LyfeOS's own places are swapped as in a restore, after a
/// snapshot of them in `snapshots`. A file of the person that is there and
/// differs stays, and the old one gets a name of its own beside it.
pub fn put_back(
    copy: &Path,
    places: &[Place],
    known: &[Folder],
    documents: &Path,
    snapshots: &Path,
    when: &str,
    watch: &mut Watch,
) -> io::Result<Report> {
    let bad = || io::Error::new(io::ErrorKind::NotFound, "that is not a folder LyfeOS made");
    let name = copy
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(bad)?;
    let root = copy.parent().ok_or_else(bad)?;
    let mut told = |path: &Path| (watch.progress)(path, 0);
    let before = format!("{when} before restore");
    snapshot::take(places, snapshots, &before, &mut told)?;
    snapshot::restore(places, root, name, &mut told)?;
    let mut report = Report::default();
    let folders = match fs::read_dir(copy.join(FOLDERS)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(report),
        folders => folders?,
    };
    for folder in folders {
        let folder = folder?;
        let name = folder.file_name();
        let home = known
            .iter()
            .find(|one| name.eq_ignore_ascii_case(&one.name));
        let to = match home {
            Some(home) => home.path.clone(),
            None => documents.join(OTHERS).join(&name),
        };
        copy_new(&folder.path(), &to, &[], &mut report, watch)?;
    }
    Ok(report)
}

/// Copies what is not there yet. One bad file is written down and does not
/// stop the rest; only the person does.
fn copy_new(
    from: &Path,
    to: &Path,
    skip: &[PathBuf],
    report: &mut Report,
    watch: &mut Watch,
) -> io::Result<()> {
    let problem = |path: &Path, error: io::Error| format!("{}: {error}", path.display());
    let entries = match fs::create_dir_all(to).and_then(|()| fs::read_dir(from)) {
        Ok(entries) => entries,
        Err(error) => {
            report.problems.push(problem(from, error));
            return Ok(());
        }
    };
    for entry in entries {
        watch.go_on()?;
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                report.problems.push(problem(from, error));
                continue;
            }
        };
        let source = entry.path();
        if leaves_out(&source, skip) {
            continue;
        }
        let about = entry
            .file_type()
            .and_then(|kind| Ok((kind, entry.metadata()?)));
        let (kind, about) = match about {
            Ok(about) => about,
            Err(error) => {
                report.problems.push(problem(&source, error));
                continue;
            }
        };
        // Links and junctions point outside, so they are never followed.
        if kind.is_dir() {
            copy_new(&source, &to.join(entry.file_name()), skip, report, watch)?;
        } else if kind.is_file() && only_online(&about) {
            report.online += 1;
        } else if kind.is_file() {
            (watch.progress)(&source, report.copied.bytes);
            match copy_beside(&source, to) {
                Ok(Some(bytes)) => {
                    report.copied.files += 1;
                    report.copied.bytes += bytes;
                }
                Ok(None) => report.same += 1,
                Err(error) => report.problems.push(problem(&source, error)),
            }
        }
    }
    Ok(())
}

/// `None` when the same file is there already.
fn copy_beside(source: &Path, to: &Path) -> io::Result<Option<u64>> {
    let name = source.file_name().unwrap_or_default().to_string_lossy();
    let (stem, dot, end) = match name.rfind('.') {
        Some(at) if at > 0 => (&name[..at], ".", &name[at + 1..]),
        _ => (&*name, "", ""),
    };
    let first = to.join(source.file_name().unwrap_or_default());
    let others = (1..100).map(|count| {
        let count = if count == 1 {
            String::new()
        } else {
            format!(" {count}")
        };
        to.join(format!("{stem} (old PC{count}){dot}{end}"))
    });
    for target in std::iter::once(first).chain(others) {
        match fs::symlink_metadata(&target) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                // Under another name first: a cut-off file never looks whole.
                let part = to.join(format!("{name}{PART}"));
                let copied = snapshot::copy_file(source, &part)
                    .and_then(|bytes| fs::rename(&part, &target).map(|()| bytes));
                if copied.is_err() {
                    let _ = fs::remove_file(&part);
                }
                return copied.map(Some);
            }
            Err(error) => return Err(error),
            Ok(about) if about.is_file() && snapshot::same(source, &target)? => return Ok(None),
            Ok(_) => {}
        }
    }
    Err(io::Error::other("too many files with this name"))
}

fn leaves_out(path: &Path, skip: &[PathBuf]) -> bool {
    // Windows makes this one again, with the folder's name and picture.
    path.file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("desktop.ini"))
        || skip.iter().any(|skip| skip == path)
}

/// OneDrive shows files that are not on the PC. Reading one downloads it.
#[cfg(windows)]
fn only_online(about: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    about.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}

#[cfg(not(windows))]
fn only_online(_: &fs::Metadata) -> bool {
    false
}
