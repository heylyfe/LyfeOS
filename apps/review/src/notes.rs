//! Your ticks and comments. They are kept in your own LyfeOS folder, never in
//! the folder that you review.

use crate::diff::{Kind, Row};
use crate::git::File;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    pub path: String,
    pub line: u32,
    /// The line is only in the old file.
    #[serde(default)]
    pub removed: bool,
    /// The line itself, to find it again and to show the agent.
    pub text: String,
    pub words: String,
}

/// What you did in one folder.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notes {
    pub folder: String,
    pub used: u64,
    /// The files you ticked, with how they were then.
    #[serde(default)]
    ticks: BTreeMap<String, String>,
    #[serde(default)]
    pub comments: Vec<Comment>,
}

impl Notes {
    /// You saw this file, and it is still the same.
    pub fn is_ticked(&self, file: &File) -> bool {
        self.ticks.get(&file.path) == Some(&file.print)
    }

    pub fn tick(&mut self, file: &File, on: bool) {
        if on {
            self.ticks.insert(file.path.clone(), file.print.clone());
        } else {
            self.ticks.remove(&file.path);
        }
    }

    /// The rows with each comment under its line. When a line moved, its
    /// comment follows; when it is gone, the comment is at the top.
    pub fn among(&self, path: &str, rows: &[Row]) -> Vec<Row> {
        let mut under: BTreeMap<usize, Vec<Row>> = BTreeMap::new();
        for (index, comment) in self.comments.iter().enumerate() {
            if comment.path != path {
                continue;
            }
            let same = |row: &&(usize, &Row)| {
                let row = row.1;
                row.is_line()
                    && (row.kind == Kind::Removed) == comment.removed
                    && row.text == comment.text
            };
            let all: Vec<(usize, &Row)> = rows.iter().enumerate().collect();
            let near = all.iter().filter(same);
            let place = near.min_by_key(|(_, row)| row.line.abs_diff(comment.line));
            let words = match place {
                Some(_) => comment.words.clone(),
                None => format!(
                    "{} (its line is gone: {})",
                    comment.words,
                    comment.text.trim()
                ),
            };
            let row = Row::new(Kind::Comment(index), 0, &words);
            let place = place.map_or(0, |(place, _)| place + 1);
            under.entry(place).or_default().push(row);
        }
        let mut result = under.remove(&0).unwrap_or_default();
        for (index, row) in rows.iter().enumerate() {
            result.push(row.clone());
            result.extend(under.remove(&(index + 1)).unwrap_or_default());
        }
        result
    }

    /// All comments as one text for the agent.
    pub fn text(&self, name: &str, branch: Option<&str>) -> String {
        let on = branch.map(|branch| format!(", branch {branch}"));
        let mut text = format!("Review of {name}{}\n", on.unwrap_or_default());
        let mut comments: Vec<&Comment> = self.comments.iter().collect();
        comments.sort_by_key(|comment| (&comment.path, comment.line));
        for comment in comments {
            let removed = if comment.removed { " (removed)" } else { "" };
            text.push_str(&format!(
                "\n{}:{}{removed}\n> {}\n{}\n",
                comment.path,
                comment.line,
                comment.text.trim(),
                comment.words
            ));
        }
        text
    }
}

pub struct Store {
    folder: PathBuf,
}

impl Store {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    pub fn for_user() -> Result<Self, String> {
        let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
        Ok(Self::new(
            PathBuf::from(local).join("LyfeOS").join("Review"),
        ))
    }

    fn file(&self, folder: &str) -> PathBuf {
        // FNV-1a, because the standard hash may change with a new Rust.
        let hash = folder
            .to_lowercase()
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325, |hash: u64, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
            });
        self.folder.join(format!("{hash:016x}.json"))
    }

    pub fn load(&self, folder: &Path) -> Result<Notes, String> {
        let folder = folder.to_string_lossy().into_owned();
        let mut notes = match fs::read(self.file(&folder)) {
            Ok(text) => serde_json::from_slice(&text)
                .map_err(|error| format!("your comments could not be read: {error}"))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Notes::default(),
            Err(error) => return Err(format!("your comments could not be read: {error}")),
        };
        notes.folder = folder;
        Ok(notes)
    }

    pub fn save(&self, notes: &mut Notes) -> Result<(), String> {
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        notes.used = since.map_or(0, |since| since.as_secs());
        let save = || -> std::io::Result<()> {
            fs::create_dir_all(&self.folder)?;
            let file = self.file(&notes.folder);
            let new = file.with_extension("new");
            fs::write(&new, serde_json::to_vec_pretty(&notes)?)?;
            fs::rename(new, file)
        };
        save().map_err(|error| format!("that could not be kept: {error}"))
    }

    /// The folders you reviewed last, the newest first.
    pub fn recent(&self) -> Vec<String> {
        let files = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let files = files.map(|entry| entry.path());
        let mut all: Vec<Notes> = files
            .filter(|path| path.extension().is_some_and(|kind| kind == "json"))
            .filter_map(|path| serde_json::from_slice(&fs::read(path).ok()?).ok())
            .collect();
        all.sort_by_key(|notes| std::cmp::Reverse(notes.used));
        all.into_iter().take(8).map(|notes| notes.folder).collect()
    }
}
