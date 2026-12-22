//! Asks Git what changed, without letting the folder run anything.
//!
//! A folder's own settings can name programs that `git diff` starts: filters,
//! text converters, diff tools, file watchers, hooks and helpers that fetch
//! missing files. All of those are switched off for each call, and Git is told
//! not to write, not even to refresh its index.

use crate::diff::{self, Row};
use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

/// More of one file's changes than this is left out.
const MOST_BYTES: u64 = 4 * 1024 * 1024;
/// The list of files, however many there are.
const MOST_LIST: u64 = 64 * 1024 * 1024;
/// What Git compares with when there is no commit yet.
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
/// Names of branches that others start from.
const TRUNKS: [&str; 5] = ["main", "master", "develop", "dev", "trunk"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Since the last commit.
    Open,
    /// Everything on this branch, committed or not.
    Branch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    New,
    Changed,
    Deleted,
    Moved,
    Conflict,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub path: String,
    /// Its name before, for a moved file.
    pub before: Option<String>,
    pub state: State,
    /// Lines added and removed, unknown for a new or binary file.
    pub count: Option<(u32, u32)>,
    /// Git doesn't follow it yet.
    pub untracked: bool,
    /// Changes when the file does, so a tick is about what you saw.
    pub print: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changes {
    /// What the files are compared with, in Git's words.
    pub base: String,
    /// The same for people, such as "vibe/main".
    pub since: String,
    pub files: Vec<File>,
}

#[derive(Clone, Debug)]
pub struct Repo {
    git: PathBuf,
    root: PathBuf,
    pub branch: Option<String>,
    /// The filters this folder or this PC has, each switched off by name.
    filters: Vec<String>,
}

impl Repo {
    /// The Git folder that `folder` is in.
    pub fn open(git: &Path, folder: &Path) -> Result<Self, String> {
        let mut repo = Self {
            git: git.to_owned(),
            root: folder.to_owned(),
            branch: None,
            filters: Vec::new(),
        };
        // Said first, because Git's words for it are not clear.
        if !folder.is_dir() {
            return Err(format!("{} is not there", folder.display()));
        }
        let root = repo.line(&["rev-parse", "--show-toplevel"])?;
        repo.root = PathBuf::from(root);
        let names = ["config", "-z", "--name-only", "--get-regexp", r"^filter\."];
        // Git answers with an error when there are none.
        let names = repo.run(&names, MOST_LIST).unwrap_or_default().0;
        for name in names.split(|byte| *byte == 0) {
            let name = String::from_utf8_lossy(name);
            let driver = name
                .strip_prefix("filter.")
                .and_then(|name| name.rsplit_once('.'));
            if let Some((driver, _)) = driver {
                if !repo.filters.iter().any(|known| known == driver) {
                    repo.filters.push(driver.to_owned());
                }
            }
        }
        repo.branch = repo.line(&["symbolic-ref", "-q", "--short", "HEAD"]).ok();
        Ok(repo)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn name(&self) -> String {
        let name = self.root.file_name();
        name.map_or_else(
            || "This folder".into(),
            |name| name.to_string_lossy().into(),
        )
    }

    pub fn changes(&self, scope: Scope) -> Result<Changes, String> {
        let head = self.line(&["rev-parse", "-q", "--verify", "HEAD^{commit}"]);
        let (base, since) = match (scope, head) {
            (Scope::Open, Ok(head)) => (head, "the last commit".to_owned()),
            (Scope::Open, Err(_)) => (EMPTY_TREE.to_owned(), "an empty folder".to_owned()),
            (Scope::Branch, _) => self.trunk()?,
        };
        let mut args = vec!["diff", "--raw", "--numstat", "-z", "--abbrev=40"];
        args.extend(FLAGS);
        args.extend([base.as_str(), "--"]);
        let (list, cut) = self.run(&args, MOST_LIST)?;
        let others = ["ls-files", "--others", "--exclude-standard", "-z"];
        let (others, more) = self.run(&others, MOST_LIST)?;
        if cut || more {
            return Err("there are too many changed files".into());
        }
        let mut files = read_list(&list);
        for path in others
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
        {
            files.push(File {
                path: String::from_utf8_lossy(path).into_owned(),
                before: None,
                state: State::New,
                count: None,
                untracked: true,
                print: String::new(),
            });
        }
        for file in &mut files {
            let stamp = stamp(&self.root.join(&file.path));
            file.print = format!("{} {stamp}", file.print);
        }
        files.sort_by_cached_key(|file| file.path.to_lowercase());
        Ok(Changes { base, since, files })
    }

    /// The rows of one file.
    pub fn read(&self, base: &str, file: &File) -> Result<Vec<Row>, String> {
        if file.untracked {
            return self.read_new(&file.path);
        }
        let mut args = vec!["--literal-pathspecs", "diff", "--patch", "-U3"];
        args.extend(FLAGS);
        args.extend([base, "--", &file.path]);
        args.extend(file.before.as_deref());
        let (patch, cut) = self.run(&args, MOST_BYTES)?;
        Ok(diff::rows(&patch, cut))
    }

    fn read_new(&self, path: &str) -> Result<Vec<Row>, String> {
        let remark = |text| Ok(vec![Row::new(diff::Kind::Remark, 0, text)]);
        let full = self.root.join(path);
        let about = fs::symlink_metadata(&full).map_err(|error| error.to_string())?;
        if about.is_dir() {
            return remark("This folder has its own Git. Open it by itself.");
        }
        // A link can lead anywhere, also out of this folder.
        if !about.is_file() {
            return remark("This is a link, not a file.");
        }
        let mut content = Vec::new();
        let file = fs::File::open(&full).map_err(|error| error.to_string())?;
        let read = file.take(MOST_BYTES).read_to_end(&mut content);
        read.map_err(|error| error.to_string())?;
        Ok(diff::new_file(&content, about.len() > MOST_BYTES))
    }

    /// The commit where this branch left a trunk, and that trunk's name. With
    /// more trunks, the one it left last.
    fn trunk(&self) -> Result<(String, String), String> {
        let format = "--format=%(refname)";
        let refs = ["for-each-ref", format, "refs/heads", "refs/remotes"];
        let refs = String::from_utf8_lossy(&self.run(&refs, MOST_LIST)?.0).into_owned();
        let own = self
            .branch
            .as_ref()
            .map(|name| format!("refs/heads/{name}"));
        let mut best: Option<(u32, String, String)> = None;
        for name in refs.lines().filter(|name| Some(*name) != own.as_deref()) {
            if !name
                .rsplit('/')
                .next()
                .is_some_and(|last| TRUNKS.contains(&last))
            {
                continue;
            }
            let Ok(base) = self.line(&["merge-base", "HEAD", name]) else {
                continue;
            };
            let count = self.line(&["rev-list", "--count", &format!("{base}..HEAD")])?;
            let count = count.parse().unwrap_or(u32::MAX);
            if best.as_ref().is_none_or(|(least, _, _)| count < *least) {
                let short = name.strip_prefix("refs/heads/").or_else(|| {
                    name.strip_prefix("refs/remotes/")?
                        .split_once('/')
                        .map(|x| x.1)
                });
                best = Some((count, base, short.unwrap_or(name).to_owned()));
            }
        }
        let (_, base, name) = best.ok_or("there is no main branch to compare with")?;
        Ok((base, name))
    }

    fn line(&self, args: &[&str]) -> Result<String, String> {
        let (text, _) = self.run(args, 64 * 1024)?;
        Ok(String::from_utf8_lossy(&text).trim_end().to_owned())
    }

    /// What Git writes, at most this much, and whether there was more.
    fn run(&self, args: &[&str], most: u64) -> Result<(Vec<u8>, bool), String> {
        let mut command = Command::new(&self.git);
        for (name, _) in std::env::vars_os() {
            // Someone else's settings for Git, such as another folder to use.
            if name.to_string_lossy().to_uppercase().starts_with("GIT_") {
                command.env_remove(name);
            }
        }
        let mut settings: Vec<(String, &str)> = [
            ("core.fsmonitor", "false"),
            ("core.hooksPath", "/lyfeos/no/hooks"),
            ("core.quotePath", "false"),
            ("core.bigFileThreshold", "20m"),
            // Without a commit graph Git needs no more than is there.
            ("protocol.allow", "never"),
        ]
        .map(|(name, value)| (name.to_owned(), value))
        .into();
        for driver in &self.filters {
            for part in ["clean", "smudge", "process"] {
                settings.push((format!("filter.{driver}.{part}"), ""));
            }
            settings.push((format!("filter.{driver}.required"), "false"));
        }
        // Not as `-c`: a filter's name can have a "=" in it.
        command.env("GIT_CONFIG_COUNT", settings.len().to_string());
        for (index, (name, value)) in settings.iter().enumerate() {
            command.env(format!("GIT_CONFIG_KEY_{index}"), name);
            command.env(format!("GIT_CONFIG_VALUE_{index}"), value);
        }
        command
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_ALLOW_PROTOCOL", "none")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("LC_ALL", "C")
            .args(["--no-pager", "--no-replace-objects", "-C"])
            .arg(&self.root)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command
            .spawn()
            .map_err(|error| format!("Git did not start: {error}"))?;
        let mut errors = child.stderr.take().ok_or("Git has no output")?;
        // Both at once, or Git waits when one of them is full.
        let errors = std::thread::spawn(move || {
            let mut text = Vec::new();
            let _ = errors.by_ref().take(4096).read_to_end(&mut text);
            let _ = std::io::copy(&mut errors, &mut std::io::sink());
            String::from_utf8_lossy(&text).into_owned()
        });
        let mut output = Vec::new();
        let stdout = child.stdout.take().ok_or("Git has no output")?;
        let read = stdout.take(most + 1).read_to_end(&mut output);
        let cut = output.len() as u64 > most;
        if cut || read.is_err() {
            let _ = child.kill();
        }
        let status = child.wait().map_err(|error| error.to_string())?;
        read.map_err(|error| error.to_string())?;
        let errors = errors.join().unwrap_or_default();
        if cut {
            output.truncate(most as usize);
            return Ok((output, true));
        }
        if !status.success() {
            return Err(explained(&errors));
        }
        Ok((output, false))
    }
}

/// No tool of the folder, nothing inside a folder with its own Git, no colours.
const FLAGS: [&str; 7] = [
    "--no-ext-diff",
    "--no-textconv",
    "--no-color",
    "--no-relative",
    "--ignore-submodules=dirty",
    "--submodule=short",
    "-M",
];

fn explained(errors: &str) -> String {
    let line = errors.lines().find(|line| !line.starts_with("warning:"));
    let line = line.unwrap_or("it gave no reason").trim();
    if line.contains("not a git repository") {
        return "this folder does not use Git".into();
    }
    if line.contains("dubious ownership") {
        return "this folder belongs to another user, so Git refuses it".into();
    }
    let line = line.strip_prefix("fatal: ").unwrap_or(line);
    format!("Git said: {}", line.chars().take(200).collect::<String>())
}

/// Reads `git diff --raw --numstat -z`: first the files, then their counts.
fn read_list(list: &[u8]) -> Vec<File> {
    let mut parts = list
        .split(|byte| *byte == 0)
        .map(|part| String::from_utf8_lossy(part).into_owned());
    let mut files: Vec<File> = Vec::new();
    while let Some(part) = parts.next() {
        if let Some(about) = part.strip_prefix(':') {
            let words: Vec<&str> = about.split(' ').collect();
            let (Some(old), Some(letter)) = (words.get(2), words.get(4)) else {
                continue;
            };
            let state = match letter.chars().next() {
                Some('A') => State::New,
                Some('D') => State::Deleted,
                Some('R') => State::Moved,
                Some('U') => State::Conflict,
                _ => State::Changed,
            };
            let before = (state == State::Moved).then(|| parts.next()).flatten();
            let Some(path) = parts.next() else {
                break;
            };
            if let Some(known) = files.iter_mut().find(|file| file.path == path) {
                // A conflict is named twice.
                if state == State::Conflict {
                    known.state = state;
                }
                continue;
            }
            files.push(File {
                path,
                before,
                state,
                count: None,
                untracked: false,
                print: (*old).to_owned(),
            });
        } else if let Some((added, rest)) = part.split_once('\t') {
            let Some((removed, path)) = rest.split_once('\t') else {
                continue;
            };
            let path = if path.is_empty() {
                // A moved file: its old name, then its new one.
                parts.next();
                parts.next().unwrap_or_default()
            } else {
                path.to_owned()
            };
            // Git writes "-" for a file that is not text.
            let count = added.parse().ok().zip(removed.parse().ok());
            if let Some(file) = files.iter_mut().find(|file| file.path == path) {
                file.count = count;
            }
        }
    }
    files
}

/// The size and time of a file, or that it is gone.
fn stamp(path: &Path) -> String {
    let Ok(about) = fs::symlink_metadata(path) else {
        return "gone".into();
    };
    let time = about.modified().ok();
    let time = time.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    format!("{} {}", about.len(), time.unwrap_or_default().as_nanos())
}

/// Git's own program, from the folders in PATH. Never from the folder that is
/// being read, or from a relative path.
pub fn find_git() -> Result<PathBuf, String> {
    let name = if cfg!(windows) { "git.exe" } else { "git" };
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut folders: Vec<PathBuf> = std::env::split_paths(&path).collect();
    for (variable, rest) in [
        ("ProgramFiles", "Git/cmd"),
        ("LOCALAPPDATA", "Programs/Git/cmd"),
    ] {
        let start: Option<OsString> = std::env::var_os(variable);
        folders.extend(start.map(|start| PathBuf::from(start).join(rest)));
    }
    folders
        .into_iter()
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(name))
        .find(|file| file.is_file())
        .ok_or_else(|| "Git is not installed on this PC".into())
}
