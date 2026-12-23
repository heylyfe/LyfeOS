//! What the Updates window says. Finding, checking and switching releases is
//! the work of the `setup` and `updater-core` crates. This is LyfeOS's own
//! updater: it never reads or changes Windows Update.

use setup::{UpdateRow, CORE};
use std::path::{Path, PathBuf};

/// `LyfeOS-pack-1.2.0` in one of `folders`, the highest version first.
pub fn newest_pack(folders: &[PathBuf]) -> Option<PathBuf> {
    let packs = folders
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flat_map(|entries| entries.flatten().map(|entry| entry.path()));
    packs
        .filter(|path| is_pack(path))
        .filter_map(|path| Some((version(&path)?, path)))
        .max()
        .map(|(_, path)| path)
}

/// Whether this folder looks like a pack. Its signatures are checked later.
pub fn is_pack(folder: &Path) -> bool {
    folder.join(CORE).join("release.json").is_file()
}

fn version(pack: &Path) -> Option<Vec<u64>> {
    let name = pack.file_name()?.to_str()?;
    let version = name.strip_prefix("LyfeOS-pack-")?;
    version.split('.').map(|part| part.parse().ok()).collect()
}

/// Apps with an update first, then by name.
pub fn sort(rows: &mut [UpdateRow]) {
    rows.sort_by_key(|row| (!row.has_update(), row.name.to_lowercase()));
}

pub fn headline(rows: &[UpdateRow], has_pack: bool) -> String {
    let ready = rows.iter().filter(|row| row.has_update()).count();
    match ready {
        _ if rows.is_empty() => "No LyfeOS apps installed yet".into(),
        _ if !has_pack => "No pack found".into(),
        0 => "Everything is up to date".into(),
        1 => "1 update ready".into(),
        _ => format!("{ready} updates ready"),
    }
}

/// The muted line under an app's name.
pub fn note(row: &UpdateRow) -> String {
    match (&row.installed, &row.previous) {
        (None, _) => "Damaged. Run setup.exe repair from your pack.".into(),
        _ if row.has_update() => "Update ready".into(),
        (_, Some(previous)) => format!("Can go back to {previous}"),
        _ if row.available.is_none() => "Not checked".into(),
        _ => "Up to date".into(),
    }
}

/// The version at the end of an app's row.
pub fn versions(row: &UpdateRow) -> String {
    match (&row.installed, &row.available) {
        (Some(installed), Some(available)) if row.has_update() => {
            format!("{installed} \u{2192} {available}")
        }
        (Some(installed), _) => installed.clone(),
        (None, _) => String::new(),
    }
}

/// What an "Update" did, for the line under the list.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Done {
    pub updated: usize,
    pub failed: usize,
    /// Names of apps that still run the old version.
    pub open: Vec<String>,
    /// Names of apps that closed and did not open again.
    pub closed: Vec<String>,
    /// Apps that a game kept from updating.
    pub waiting: usize,
}

pub fn summary(done: &Done) -> String {
    if done.waiting > 0 && done.updated + done.failed == 0 {
        return "Updates wait while a game runs or Game mode is on.".into();
    }
    let mut said = vec![format!("Updated {}.", done.updated)];
    if done.failed > 0 {
        said.push(format!(
            "Not updated: {}, still working as before.",
            done.failed
        ));
    }
    if done.waiting > 0 {
        said.push(format!("{} wait for your game to end.", done.waiting));
    }
    if !done.closed.is_empty() {
        said.push(format!("Please open {} yourself.", names(&done.closed)));
    }
    if !done.open.is_empty() {
        said.push(format!(
            "Close {} to change to the new version.",
            names(&done.open)
        ));
    }
    said.join(" ")
}

/// `Mail`, `Mail and Notes`, or `Mail, Notes and 3 more`.
pub fn names(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [one, two] => format!("{one} and {two}"),
        [one, two, more @ ..] => format!("{one}, {two} and {} more", more.len()),
    }
}

#[cfg(windows)]
pub mod windows;

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, installed: &str, available: &str) -> UpdateRow {
        let some = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        UpdateRow {
            id: name.to_lowercase(),
            name: name.into(),
            installed: some(installed),
            available: some(available),
            previous: None,
        }
    }

    #[test]
    fn the_newest_real_pack_wins() {
        let dir = tempfile::tempdir().unwrap();
        let (one, two) = (dir.path().join("one"), dir.path().join("two"));
        for pack in [
            one.join("LyfeOS-pack-0.9.0"),
            two.join("LyfeOS-pack-0.10.0"),
            two.join("Holiday photos"),
        ] {
            std::fs::create_dir_all(pack.join("setup")).unwrap();
            std::fs::write(pack.join("setup/release.json"), "{}").unwrap();
        }
        // No release in it, so not a pack.
        std::fs::create_dir_all(one.join("LyfeOS-pack-2.0.0")).unwrap();
        let folders = [one, dir.path().join("missing"), two.clone()];
        assert_eq!(newest_pack(&folders), Some(two.join("LyfeOS-pack-0.10.0")));
        assert_eq!(newest_pack(&[]), None);
    }

    #[test]
    fn the_summary_says_what_is_left_to_do() {
        let named = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
        let mut done = Done {
            updated: 3,
            ..Done::default()
        };
        assert_eq!(summary(&done), "Updated 3.");
        done.open = named(&["Notes"]);
        let open = "Updated 3. Close Notes to change to the new version.";
        assert_eq!(summary(&done), open);
        done.open = named(&["Notes", "Mail"]);
        assert!(summary(&done).contains("Close Notes and Mail to"));
        done.open = named(&["Notes", "Mail", "Clock", "Media"]);
        assert!(summary(&done).contains("Close Notes, Mail and 2 more to"));
        done = Done {
            updated: 1,
            failed: 1,
            waiting: 2,
            closed: named(&["Clock"]),
            ..Done::default()
        };
        let all = "Updated 1. Not updated: 1, still working as before. \
                   2 wait for your game to end. Please open Clock yourself.";
        assert_eq!(summary(&done), all);
        done = Done {
            waiting: 2,
            ..Done::default()
        };
        assert!(summary(&done).starts_with("Updates wait while a game runs"));
    }

    #[test]
    fn rows_say_what_can_be_done() {
        let mut rows = [
            row("Clock", "0.2.0", "0.2.0"),
            row("Mail", "0.1.0", "0.2.0"),
            row("Notes", "", "0.2.0"),
        ];
        rows[0].previous = Some("0.1.0".into());
        sort(&mut rows);
        let said: Vec<_> = rows.iter().map(|r| (versions(r), note(r))).collect();
        assert_eq!(rows[0].name, "Mail");
        assert_eq!(said[0], ("0.1.0 → 0.2.0".into(), "Update ready".into()));
        assert_eq!(said[1], ("0.2.0".into(), "Can go back to 0.1.0".into()));
        assert!(said[2].1.starts_with("Damaged"));
        assert!(note(&row("Clock", "0.2.0", "")).contains("Not checked"));
        assert_eq!(headline(&rows, true), "1 update ready");
        assert_eq!(headline(&rows[1..], true), "Everything is up to date");
        assert_eq!(headline(&rows, false), "No pack found");
        assert_eq!(headline(&[], true), "No LyfeOS apps installed yet");
    }
}
