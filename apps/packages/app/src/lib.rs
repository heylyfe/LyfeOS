//! The "my PC" file: which apps are on this PC, so a fresh Windows can get
//! them back. It is a normal WinGet export, with the names of the apps that
//! WinGet cannot reinstall added to it.

use packages::{CallControl, CancellationToken, CommandRunner};
use serde_json::{json, Value};
use std::io;
use std::path::Path;
use std::time::Duration;

const SCHEMA: &str = "https://aka.ms/winget-packages.schema.2.0.json";
/// WinGet's file format allows extra keys at the top.
const EXTRA: &str = "LyfeOS";
const BY_HAND: &str = "ReinstallByHand";

#[derive(Clone, Debug, PartialEq)]
pub struct PcFile {
    json: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Missing,
    ByHand,
    OnThisPc,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            Self::Missing => "Not on this PC",
            Self::ByHand => "Reinstall by hand",
            Self::OnThisPc => "On this PC",
        }
    }
}

impl PcFile {
    pub fn parse(text: &str) -> Result<Self, String> {
        let json: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|_| "This is not a my PC file.".to_string())?;
        if !json["Sources"].is_array() {
            return Err("This is not a my PC file.".into());
        }
        Ok(Self { json })
    }

    fn new(export: &str, by_hand: Vec<String>) -> Result<Self, String> {
        let mut file = Self::parse(export).map_err(|_| "WinGet wrote an unreadable list.")?;
        file.json[EXTRA] = json!({ BY_HAND: by_hand });
        Ok(file)
    }

    pub fn text(&self) -> String {
        format!("{:#}\n", self.json)
    }

    /// WinGet's names for the apps it can reinstall.
    pub fn ids(&self) -> Vec<&str> {
        let sources = self.json["Sources"].as_array().into_iter().flatten();
        sources
            .flat_map(|source| source["Packages"].as_array().into_iter().flatten())
            .filter_map(|package| package["PackageIdentifier"].as_str())
            .collect()
    }

    /// Names of the apps WinGet found but cannot reinstall.
    pub fn by_hand(&self) -> Vec<&str> {
        let names = self.json[EXTRA][BY_HAND].as_array().into_iter().flatten();
        names.filter_map(Value::as_str).collect()
    }

    /// Every app in this file, the ones that still need work first.
    pub fn compare(&self, this_pc: &Self) -> Vec<(&str, State)> {
        let here = |list: Vec<&str>, name: &str| {
            list.iter()
                .any(|one| one.to_lowercase() == name.to_lowercase())
        };
        let mut rows = Vec::new();
        for id in self.ids() {
            let on_pc = here(this_pc.ids(), id);
            rows.push((
                id,
                if on_pc {
                    State::OnThisPc
                } else {
                    State::Missing
                },
            ));
        }
        for name in self.by_hand() {
            let on_pc = here(this_pc.by_hand(), name);
            rows.push((
                name,
                if on_pc {
                    State::OnThisPc
                } else {
                    State::ByHand
                },
            ));
        }
        rows.sort_by_key(|(name, state)| (*state, name.to_lowercase()));
        rows.dedup();
        rows
    }

    /// What to hand to `winget import`: only the apps this PC lacks, and only
    /// their name and version. A file can also carry installer arguments, and
    /// those should not run because someone opened a file.
    pub fn missing(&self, this_pc: &Self) -> Value {
        let rows = self.compare(this_pc);
        let is_missing = |id: &str| rows.contains(&(id, State::Missing));
        let mut sources = Vec::new();
        for source in self.json["Sources"].as_array().into_iter().flatten() {
            let packages: Vec<Value> = source["Packages"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|package| {
                    let id = package["PackageIdentifier"].as_str();
                    id.is_some_and(is_missing)
                })
                .map(|package| {
                    let mut wanted = json!({});
                    for key in ["PackageIdentifier", "Version", "Channel", "Scope"] {
                        if let Some(value) = package.get(key) {
                            wanted[key] = value.clone();
                        }
                    }
                    wanted
                })
                .collect();
            if !packages.is_empty() {
                sources.push(json!({
                    "SourceDetails": source["SourceDetails"],
                    "Packages": packages,
                }));
            }
        }
        json!({ "$schema": SCHEMA, "Sources": sources })
    }
}

/// Asks WinGet what is installed. `temp` is a file it may write and that is
/// gone afterwards. The flag says that Store apps could not be matched.
pub fn read_this_pc(
    runner: &mut impl CommandRunner,
    temp: &Path,
    stop: &CancellationToken,
) -> Result<(PcFile, bool), String> {
    let result = export(runner, temp, stop, false).and_then(|file| match file {
        Some(file) => Ok((file, false)),
        // The Store source has terms that must be accepted in WinGet first.
        // Accepting them is not up to this app, so go on without the Store.
        None => match export(runner, temp, stop, true)? {
            Some(file) => Ok((file, true)),
            None => Err("WinGet could not list the apps. Try `winget list` in Terminal.".into()),
        },
    });
    let _ = std::fs::remove_file(temp);
    result
}

fn export(
    runner: &mut impl CommandRunner,
    temp: &Path,
    stop: &CancellationToken,
    without_store: bool,
) -> Result<Option<PcFile>, String> {
    let _ = std::fs::remove_file(temp);
    let mut args = vec![
        "export".to_string(),
        "--output".into(),
        temp.to_string_lossy().into_owned(),
        "--disable-interactivity".into(),
    ];
    if without_store {
        args.extend(["--source".into(), "winget".into()]);
    }
    let control = CallControl::new(Duration::from_secs(120), stop.clone());
    let output = runner
        .run("winget", &args, Some(&control))
        .map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => {
                "WinGet is not on this PC. Install App Installer from the Microsoft Store.".into()
            }
            io::ErrorKind::TimedOut => "WinGet took longer than two minutes.".into(),
            _ => format!("WinGet could not start: {error}"),
        })?;
    if !output.success {
        return Ok(None);
    }
    let text = std::fs::read_to_string(temp)
        .map_err(|error| format!("Could not read WinGet's list: {error}"))?;
    PcFile::new(&text, unmatched(&output.stdout)).map(Some)
}

/// WinGet names each app it cannot match on a line of its own, after a colon.
/// The words before the colon are in the language of Windows.
fn unmatched(output: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in output.lines() {
        let line = plain(line).replace('：', ": ");
        let Some((reason, name)) = line.split_once(": ") else {
            continue;
        };
        // The same kind of line says that an exported app has licence terms.
        let reason = reason.to_lowercase();
        let licence = ["licen", "lizenz"].iter().any(|word| reason.contains(word));
        let name = name.trim().to_string();
        if !licence && !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// Drops colour codes and what a progress bar wrote before a carriage return.
fn plain(line: &str) -> String {
    let line = line.trim_end().rsplit('\r').next().unwrap_or_default();
    let mut text = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            text.push(c);
        } else if chars.next() == Some('[') {
            chars.by_ref().find(char::is_ascii_alphabetic);
        }
    }
    text
}

/// Installs in WinGet's own window, where its questions and progress show.
/// Licence terms are asked there; nothing is accepted ahead.
pub fn import_args(file: &Path) -> Vec<String> {
    vec![
        "import".into(),
        "--import-file".into(),
        file.to_string_lossy().into_owned(),
        "--no-upgrade".into(),
        // One app that left the source should not stop the others.
        "--ignore-unavailable".into(),
        // Keeps the window open until a key is pressed.
        "--wait".into(),
    ]
}

/// Installs one app from WinGet's list, in WinGet's own window.
pub fn install_args(id: &str) -> Vec<String> {
    one_app("install", id)
}

pub fn uninstall_args(id: &str) -> Vec<String> {
    one_app("uninstall", id)
}

/// An app that WinGet has a newer version of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    pub name: String,
    /// WinGet cuts long ones and ends them with `…`.
    pub id: String,
    pub from: String,
    pub to: String,
}

/// Asks WinGet which apps have a newer version. Changes nothing.
pub fn read_updates(
    runner: &mut impl CommandRunner,
    stop: &CancellationToken,
) -> Result<Vec<Update>, String> {
    let args = ["upgrade", "--source", "winget", "--disable-interactivity"];
    let control = CallControl::new(Duration::from_secs(120), stop.clone());
    let output = runner
        .run("winget", &args.map(str::to_string), Some(&control))
        .map_err(|error| format!("WinGet could not look for updates: {error}"))?;
    // "No installed package found" and "no applicable upgrade".
    let nothing = [Some(0x8A15_0014_u32 as i32), Some(0x8A15_002B_u32 as i32)];
    if output.success || nothing.contains(&output.code) {
        Ok(updates(&output.stdout))
    } else {
        Err("WinGet could not look for updates. Try `winget upgrade` in Terminal.".into())
    }
}

/// The titles of WinGet's table are in the language of Windows, but the columns
/// always stand in the same order, so they are found by place.
fn updates(output: &str) -> Vec<Update> {
    let lines: Vec<Vec<char>> = output.lines().map(|l| plain(l).chars().collect()).collect();
    let is_rule = |line: &Vec<char>| line.len() > 9 && line.iter().all(|c| *c == '-');
    let Some(rule) = lines.iter().position(is_rule).filter(|rule| *rule > 0) else {
        return Vec::new();
    };
    let titles = &lines[rule - 1];
    let starts: Vec<usize> = (0..titles.len())
        .filter(|&at| titles[at] != ' ' && (at == 0 || titles[at - 1] == ' '))
        .collect();
    if starts.len() < 4 {
        return Vec::new();
    }
    let row = |line: &Vec<char>| {
        let cell = |column: usize| {
            let end = starts.get(column + 1).map_or(line.len(), |end| *end);
            let text: String = line
                .get(starts[column]..end.min(line.len()))?
                .iter()
                .collect();
            let text = text.trim().to_string();
            // A sentence below the table has spaces where an app has none.
            (!text.is_empty() && (column == 0 || column == 2 || !text.contains(' ')))
                .then_some(text)
        };
        Some(Update {
            name: cell(0)?,
            id: cell(1)?,
            from: cell(2)?,
            to: cell(3)?,
        })
    };
    lines[rule + 1..].iter().map_while(row).collect()
}

/// Updates everything in WinGet's own window. WinGet leaves out apps that are
/// pinned and apps whose version it does not know, and says so there.
pub fn update_all_args() -> Vec<String> {
    let args = ["upgrade", "--all", "--source", "winget", "--wait"];
    args.map(str::to_string).into()
}

fn one_app(what: &str, id: &str) -> Vec<String> {
    let args = [what, "--id", id, "--exact", "--source", "winget", "--wait"];
    args.map(str::to_string).into()
}

pub mod icons;
pub mod linux;
#[cfg(windows)]
pub mod my_pc;
#[cfg(windows)]
pub mod net;
pub mod store;
#[cfg(windows)]
pub mod window;
