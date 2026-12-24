//! Snapshots: a verified copy of everything LyfeOS keeps, to go back to after
//! a big change. Plain folders, so they can be read without LyfeOS.

use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const ABOUT: &str = "snapshot.json";
const PART: &str = ".part";

/// One folder that goes into every snapshot.
#[derive(Debug, Clone)]
pub struct Place {
    /// Its folder name inside the snapshot.
    pub name: &'static str,
    pub path: PathBuf,
    /// Subfolders that apps rebuild by themselves, `/` between parts.
    pub skip: &'static [&'static str],
}

/// Where LyfeOS apps keep data and settings on this PC.
/// shortcut: a notes vault outside `Documents\LyfeOS Notes` is not included;
/// read Notepad's session file if someone moves theirs.
pub fn places(roaming: &Path, local: &Path, profile: &Path) -> Vec<Place> {
    let place = |name, path, skip| Place { name, path, skip };
    vec![
        place(
            "Roaming",
            roaming.join("LyfeOS"),
            &["Notepad/vault-cache"] as &[_],
        ),
        place("Local", local.join("LyfeOS"), &["storage"]),
        place("Clipboard", local.join("Clipboard"), &[]),
        place("Notes", profile.join("Documents").join("LyfeOS Notes"), &[]),
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub name: String,
    pub files: u64,
    pub bytes: u64,
}

#[derive(Default, Serialize, Deserialize)]
struct About {
    files: u64,
    bytes: u64,
}

/// Newest first; names start with the date. Unfinished copies are not listed.
pub fn list(root: &Path) -> io::Result<Vec<Snapshot>> {
    let entries = match fs::read_dir(root) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let about = fs::read(entry.path().join(ABOUT)).ok();
        let about = about.and_then(|bytes| serde_json::from_slice::<About>(&bytes).ok());
        if let (Some(about), false) = (about, name.ends_with(PART)) {
            found.push(Snapshot {
                name,
                files: about.files,
                bytes: about.bytes,
            });
        }
    }
    found.sort_by(|left, right| right.name.cmp(&left.name));
    Ok(found)
}

/// Copies every place into `root/name` and reads each copy back. The snapshot
/// only appears under its name once all of it is there.
pub fn take(
    places: &[Place],
    root: &Path,
    name: &str,
    progress: &mut dyn FnMut(&Path),
) -> io::Result<Snapshot> {
    let target = root.join(name);
    if target.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{name} already exists"),
        ));
    }
    let part = with_suffix(&target, PART);
    remove(&part)?;
    let mut about = About::default();
    let copied = (|| {
        fs::create_dir_all(&part)?;
        for place in places.iter().filter(|place| place.path.is_dir()) {
            copy_tree(
                &place.path,
                &part.join(place.name),
                place.skip,
                "",
                &mut about,
                progress,
            )?;
        }
        fs::write(part.join(ABOUT), serde_json::to_vec(&about)?)?;
        fs::rename(&part, &target)
    })();
    if copied.is_err() {
        let _ = remove(&part);
    }
    copied.map(|()| Snapshot {
        name: name.to_owned(),
        files: about.files,
        bytes: about.bytes,
    })
}

/// Puts back every place the snapshot holds, all of them or none. What is there
/// now is replaced, so take a snapshot of it first. A place the snapshot does
/// not hold is left alone.
pub fn restore(
    places: &[Place],
    root: &Path,
    name: &str,
    progress: &mut dyn FnMut(&Path),
) -> io::Result<()> {
    let snapshot = root.join(name);
    if !snapshot.join(ABOUT).is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("{name} is not a complete snapshot"),
        ));
    }
    let held: Vec<_> = places
        .iter()
        .filter(|place| snapshot.join(place.name).is_dir())
        .collect();
    let new = |place: &Place| with_suffix(&place.path, ".restoring");
    let old = |place: &Place| with_suffix(&place.path, ".replaced");
    // The slow part happens beside the real folders, which still work.
    let ready = held.iter().try_for_each(|place| {
        if old(place).exists() && !place.path.exists() {
            // A restore was cut off here, for example by a power cut.
            fs::rename(old(place), &place.path)?;
        }
        remove(&old(place))?;
        remove(&new(place))?;
        let from = snapshot.join(place.name);
        copy_tree(&from, &new(place), &[], "", &mut About::default(), progress)
    });
    let mut moved: Vec<&Place> = Vec::new();
    let swapped = ready.and_then(|()| {
        held.iter().try_for_each(|place| {
            let was_there = place.path.exists();
            if was_there {
                // Windows refuses this while an app has a file in there open.
                fs::rename(&place.path, old(place)).map_err(|error| in_use(&place.path, error))?;
            }
            moved.push(place);
            fs::rename(new(place), &place.path)
        })
    });
    let mut swapped = swapped;
    if swapped.is_err() {
        // One that cannot go back must not keep the others from going back.
        for place in moved {
            let _ = remove(&place.path);
            let back = old(place);
            if back.exists() && fs::rename(&back, &place.path).is_err() {
                swapped = Err(io::Error::other(format!(
                    "{} could not go back, it is now {}",
                    place.path.display(),
                    back.display()
                )));
            }
        }
    }
    for place in held {
        let _ = remove(&new(place));
        if swapped.is_ok() {
            let _ = remove(&old(place));
        }
    }
    swapped
}

fn in_use(path: &Path, error: io::Error) -> io::Error {
    io::Error::new(
        error.kind(),
        format!(
            "an app is still using {}. Close LyfeOS apps and try again ({error})",
            path.display()
        ),
    )
}

fn copy_tree(
    from: &Path,
    to: &Path,
    skip: &[&str],
    inside: &str,
    about: &mut About,
    progress: &mut dyn FnMut(&Path),
) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        let relative = format!("{inside}{}", entry.file_name().to_string_lossy());
        if skip.iter().any(|skip| skip.eq_ignore_ascii_case(&relative)) {
            continue;
        }
        // Links and junctions point outside, so they are never followed.
        let kind = entry.file_type()?;
        if kind.is_dir() {
            let inside = format!("{relative}/");
            copy_tree(&source, &target, skip, &inside, about, progress)?;
        } else if kind.is_file() {
            progress(&source);
            about.bytes += copy_file(&source, &target).map_err(|error| {
                io::Error::new(error.kind(), format!("{}: {error}", source.display()))
            })?;
            about.files += 1;
        }
    }
    Ok(())
}

pub(crate) fn copy_file(from: &Path, to: &Path) -> io::Result<u64> {
    // An app can save the file while it is being copied, so allow a second go.
    for _ in 0..2 {
        fs::copy(from, to)?;
        if same(from, to)? {
            return Ok(to.metadata()?.len());
        }
    }
    Err(io::Error::other(
        "it keeps changing, close the app using it",
    ))
}

pub(crate) fn same(left: &Path, right: &Path) -> io::Result<bool> {
    let (mut left, mut right) = (File::open(left)?, File::open(right)?);
    let mut pair = [vec![0u8; 64 * 1024], vec![0u8; 64 * 1024]];
    loop {
        let [a, b] = &mut pair;
        let read = left.read(a)?;
        if read == 0 {
            return Ok(right.read(b)? == 0);
        }
        match right.read_exact(&mut b[..read]) {
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(false),
            result => result?,
        }
        if a[..read] != b[..read] {
            return Ok(false);
        }
    }
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or(OsStr::new("")).to_owned();
    name.push(suffix);
    path.with_file_name(name)
}
