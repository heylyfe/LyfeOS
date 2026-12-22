use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use workspaces_core::{
    apply, capture as capture_workspace, ApplyReport, DenyList, Desktop, History, Layout, Monitor,
    Outcome, Rect, SkipReason, WindowResult, Workspace,
};

const MAX_SETUP_BYTES: u64 = 1024 * 1024;
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct SavedSetup {
    pub path: PathBuf,
    pub workspace: Workspace,
}

#[derive(Debug, Default)]
pub struct Loaded {
    pub setups: Vec<SavedSetup>,
    pub problems: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct SetupStore {
    root: PathBuf,
}

impl SetupStore {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn default_path() -> Result<PathBuf, String> {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|root| root.join("LyfeOS").join("Workspaces"))
            .ok_or_else(|| "LOCALAPPDATA is not set".to_owned())
    }

    pub fn load(&self) -> Result<Loaded, String> {
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Loaded::default()),
            Err(error) => return Err(format!("Could not read {}: {error}", self.root.display())),
        };
        let mut loaded = Loaded::default();
        let mut sorted = Vec::new();
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    loaded
                        .problems
                        .push(format!("Could not read a setup: {error}"));
                    continue;
                }
            };
            let path = entry.path();
            if path.extension().is_none_or(|extension| extension != "toml") {
                continue;
            }
            match read_setup(&path) {
                Ok(workspace) => sorted.push(SavedSetup { path, workspace }),
                Err(error) => loaded.problems.push(format!(
                    "{} was skipped: {error}",
                    entry.file_name().to_string_lossy()
                )),
            }
        }
        sorted.sort_by_key(|saved| saved.workspace.name.to_lowercase());
        for saved in sorted {
            let mut all: Vec<Workspace> = loaded
                .setups
                .iter()
                .map(|saved| saved.workspace.clone())
                .collect();
            all.push(saved.workspace.clone());
            if let Err(error) = Workspace::validate_set(&all) {
                loaded.problems.push(format!(
                    "{} was skipped: {error}",
                    saved.path.file_name().unwrap_or_default().to_string_lossy()
                ));
            } else {
                loaded.setups.push(saved);
            }
        }
        Ok(loaded)
    }

    pub fn create(&self, workspace: &Workspace) -> Result<SavedSetup, String> {
        let loaded = self.load()?;
        validate_with(&loaded.setups, None, workspace)?;
        let path = available_path(&self.root, &workspace.name);
        atomic_create(&path, workspace.to_toml().as_bytes())
            .map_err(|error| format!("Could not create {}: {error}", workspace.name))?;
        Ok(SavedSetup {
            path,
            workspace: workspace.clone(),
        })
    }

    pub fn save(&self, path: &Path, workspace: &Workspace) -> Result<SavedSetup, String> {
        self.check_path(path)?;
        if !path.is_file() {
            return Err(format!(
                "{} no longer exists. Reload the setups before saving.",
                path.display()
            ));
        }
        let loaded = self.load()?;
        validate_with(&loaded.setups, Some(path), workspace)?;
        atomic_write(path, workspace.to_toml().as_bytes())
            .map_err(|error| format!("Could not save {}: {error}", workspace.name))?;
        Ok(SavedSetup {
            path: path.to_owned(),
            workspace: workspace.clone(),
        })
    }

    pub fn rename(&self, saved: &SavedSetup, name: &str) -> Result<SavedSetup, String> {
        let mut workspace = saved.workspace.clone();
        workspace.name = name.trim().to_owned();
        self.save(&saved.path, &workspace)
    }

    pub fn delete(&self, saved: &SavedSetup) -> Result<(), String> {
        self.check_path(&saved.path)?;
        fs::remove_file(&saved.path)
            .map_err(|error| format!("Could not delete {}: {error}", saved.workspace.name))
    }

    fn check_path(&self, path: &Path) -> Result<(), String> {
        let valid = path.parent() == Some(self.root.as_path())
            && path
                .extension()
                .is_some_and(|extension| extension == "toml");
        valid.then_some(()).ok_or_else(|| {
            format!(
                "Refusing to change {} outside {}",
                path.display(),
                self.root.display()
            )
        })
    }
}

fn read_setup(path: &Path) -> Result<Workspace, String> {
    let size = fs::metadata(path).map_err(|error| error.to_string())?.len();
    if size > MAX_SETUP_BYTES {
        return Err("the file is larger than 1 MiB".to_owned());
    }
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    Workspace::from_toml(&text).map_err(|error| error.to_string())
}

fn validate_with(
    setups: &[SavedSetup],
    replacing: Option<&Path>,
    candidate: &Workspace,
) -> Result<(), String> {
    let mut all: Vec<Workspace> = setups
        .iter()
        .filter(|saved| replacing != Some(saved.path.as_path()))
        .map(|saved| saved.workspace.clone())
        .collect();
    all.push(candidate.clone());
    Workspace::validate_set(&all).map_err(|error| format!("Nothing changed: {error}"))
}

fn available_path(root: &Path, name: &str) -> PathBuf {
    let slug = slug(name);
    (1..)
        .map(|number| {
            let suffix = if number > 1 {
                format!("-{number}")
            } else {
                String::new()
            };
            root.join(format!("{slug}{suffix}.toml"))
        })
        .find(|path| !path.exists())
        .unwrap_or_else(|| root.join("setup.toml"))
}

fn slug(name: &str) -> String {
    let mut slug = String::new();
    let mut dash = false;
    for character in name.trim().chars() {
        if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
            if dash && !slug.is_empty() {
                slug.push('-');
            }
            dash = false;
            slug.extend(character.to_lowercase());
        } else {
            dash = true;
        }
    }
    let slug = slug
        .trim_matches(['-', '_'])
        .chars()
        .take(48)
        .collect::<String>();
    if slug.is_empty() {
        "setup".to_owned()
    } else {
        slug
    }
}

pub fn free_name(taken: impl Iterator<Item = String>) -> String {
    let taken: BTreeSet<String> = taken.map(|name| name.to_lowercase()).collect();
    (1..)
        .map(|number| format!("New setup {number}"))
        .find(|name| !taken.contains(&name.to_lowercase()))
        .unwrap_or_else(|| "New setup".to_owned())
}

pub fn blank_workspace(name: &str, monitors: &[Monitor]) -> Result<Workspace, String> {
    let workspace = Workspace {
        name: name.to_owned(),
        hotkey: None,
        auto_apply: false,
        monitors: monitors
            .iter()
            .enumerate()
            .map(|(index, monitor)| workspaces_core::MonitorSlot {
                id: format!("m{}", index + 1),
                device_path: monitor.device_path.clone(),
                last_work_area: Some(monitor.work_area),
                layout: Layout::Grid {
                    columns: 2,
                    rows: 1,
                    gap: 8,
                },
            })
            .collect(),
        rules: Vec::new(),
    };
    workspace
        .validate()
        .map_err(|error| format!("Could not create a setup: {error}"))?;
    Ok(workspace)
}

pub fn capture_current(
    desktop: &dyn Desktop,
    previous: &Workspace,
    deny: &DenyList,
) -> Result<Workspace, String> {
    let layout = |monitor: &Monitor| {
        previous
            .monitors
            .iter()
            .find(|slot| slot.device_path.eq_ignore_ascii_case(&monitor.device_path))
            .map(|slot| slot.layout.clone())
            .unwrap_or(Layout::Grid {
                columns: 2,
                rows: 1,
                gap: 8,
            })
    };
    let mut captured = capture_workspace(desktop, &previous.name, &layout, deny)
        .map_err(|error| format!("Could not save the current windows: {error}"))?;
    if let Ok(current) = std::env::current_exe() {
        let current = current.to_string_lossy().replace('/', "\\").to_lowercase();
        captured
            .rules
            .retain(|rule| rule.exe.replace('/', "\\").to_lowercase() != current);
    }
    captured.hotkey = previous.hotkey.clone();
    captured.auto_apply = previous.auto_apply;
    captured
        .validate()
        .map_err(|error| format!("Could not save the current windows: {error}"))?;
    Ok(captured)
}

pub fn apply_setup(
    desktop: &mut dyn Desktop,
    history: &mut History,
    workspace: &Workspace,
    deny: &DenyList,
) -> Result<String, String> {
    let report = apply(workspace, desktop, deny)
        .map_err(|error| format!("Could not apply {}: {error}", workspace.name))?;
    let message = report_text(&format!("Applied {}", workspace.name), &report);
    history.push(report.undo);
    Ok(message)
}

pub fn undo_setup(desktop: &mut dyn Desktop, history: &mut History, deny: &DenyList) -> String {
    match history.undo(desktop, deny) {
        Err(paused) => format!("Could not undo: {}. Nothing moved.", paused.label()),
        Ok(None) => "There is nothing to undo.".to_owned(),
        Ok(Some(results)) => results_text("Undo", &results),
    }
}

fn report_text(prefix: &str, report: &ApplyReport) -> String {
    if let Some(paused) = &report.paused {
        return format!("{}: {}. Nothing moved.", prefix, paused.label());
    }
    let mut lines = vec![results_text(prefix, &report.windows)];
    for remap in &report.remaps {
        lines.push(format!(
            "Monitor {} was unavailable; {} used its place.",
            remap.slot, remap.used
        ));
    }
    if report.topology_changed {
        lines.push(
            "Monitors changed while applying. Review the results and apply again if needed."
                .to_owned(),
        );
    }
    if !report.undo.is_empty() {
        lines.push("Undo is available.".to_owned());
    }
    lines.join("\n")
}

fn results_text(prefix: &str, results: &[WindowResult]) -> String {
    if results.is_empty() {
        return format!("{prefix}: no running windows matched. Nothing moved.");
    }
    let placed = results
        .iter()
        .filter(|result| matches!(result.outcome, Outcome::Placed { .. }))
        .count();
    let skipped = results
        .iter()
        .filter(|result| matches!(result.outcome, Outcome::Skipped(_)))
        .count();
    let failed = results.len() - placed - skipped;
    let mut lines = vec![format!(
        "{prefix}: {placed} placed, {skipped} skipped, {failed} failed."
    )];
    lines.extend(
        results
            .iter()
            .filter(|result| !matches!(result.outcome, Outcome::Placed { .. }))
            .map(outcome_text),
    );
    lines.join("\n")
}

fn outcome_text(result: &WindowResult) -> String {
    let name = if !result.title.is_empty() {
        result.title.clone()
    } else if !result.exe.is_empty() {
        result
            .exe
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&result.exe)
            .to_owned()
    } else {
        format!("Window {}", result.id.0)
    };
    match &result.outcome {
        Outcome::Placed { .. } => format!("{name}: placed."),
        Outcome::Elsewhere { wanted, actual } => format!(
            "{name}: failed to reach its zone. Wanted {}; Windows left it at {}.",
            rect_text(*wanted),
            rect_text(*actual)
        ),
        Outcome::Skipped(reason) => format!("{name}: skipped ({}).", skip_text(reason)),
        Outcome::Refused => format!("{name}: Windows refused the move (access denied)."),
        Outcome::WindowClosed => format!("{name}: the window closed before it could be moved."),
        Outcome::Failed(error) => format!("{name}: {error}"),
    }
}

fn skip_text(reason: &SkipReason) -> &'static str {
    match reason {
        SkipReason::DenyList => "on the game and anti-cheat safety list",
        SkipReason::Fullscreen => "fullscreen",
        SkipReason::Elevated => "elevated apps cannot be moved by a normal-user app",
        SkipReason::NotResponding => "the app is not responding",
    }
}

fn rect_text(rect: Rect) -> String {
    format!(
        "({}, {}) to ({}, {})",
        rect.left, rect.top, rect.right, rect.bottom
    )
}

fn temp_path(target: &Path) -> PathBuf {
    let count = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let name = target
        .file_name()
        .map(|value| value.to_string_lossy())
        .unwrap_or_else(|| "setup.toml".into());
    target.with_file_name(format!(".{name}.{}.{count}.tmp", std::process::id()))
}

fn write_temp(path: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let temporary = temp_path(path);
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    Ok(temporary)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary = write_temp(path, bytes)?;
    let result = replace_file(&temporary, path);
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn atomic_create(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary = write_temp(path, bytes)?;
    let result = fs::hard_link(&temporary, path);
    let _ = fs::remove_file(&temporary);
    result
}

#[cfg(not(windows))]
fn replace_file(temporary: &Path, path: &Path) -> io::Result<()> {
    fs::rename(temporary, path)
}

#[cfg(windows)]
fn replace_file(temporary: &Path, path: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;
    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(existing: *const u16, replacement: *const u16, flags: u32) -> i32;
        fn GetLastError() -> u32;
    }
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>()
    };
    let from = wide(temporary);
    let to = wide(path);
    let ok = unsafe {
        MoveFileExW(
            from.as_ptr(),
            to.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok != 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "MoveFileExW failed with error {}",
            unsafe { GetLastError() }
        )))
    }
}
