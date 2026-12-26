//! Standalone Explorer prototype for LyfeOS (P0/P1 transition).
//!
//! Non-elevated, reversible and standalone: no shell replacement, no registry
//! writes, no services. Tabs, dual panes, navigation, date grouping, cached
//! folder sizes from the storage engine, list/treemap modes, text preview and
//! safe file operations (new folder, recycle, copy/move between panes).
//!
//! The UI is deliberately dependency-free Win32/GDI: it renders on demand only,
//! so idle and minimized states do no continuous work. Optional administrator
//! storage mode is designed but not implemented; see EXPLORER_P0P1_REPORT.md.

mod fileops;
mod home;
mod icons;
mod menu;
#[cfg(test)]
mod menu_live_test;
mod metrics;
mod palette;
mod shell;
mod shellicons;
mod theme;
mod thumbs;
mod uia;
mod undo;
mod view;
mod win32;

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use lyfe_storage::engine::StorageEngine;
use lyfe_storage::explorer::{date_group, DateGroup, ExplorerStorage};
use lyfe_storage::model::Metric;
use lyfe_storage::treemap::{squarify, Rect};
use theme::Theme;
#[cfg(test)]
use view::columns;
use view::Row;
use win32::*;

const ROW_H_BASE: i32 = 32;
const TAB_H_BASE: i32 = 42;
const NAV_H_BASE: i32 = 48;
const CMD_H_BASE: i32 = 44;

const STATUS_H_BASE: i32 = 30;
const PREVIEW_W_BASE: i32 = 300;
const SIDEBAR_W_BASE: i32 = 232;
/// Layout metrics scale with the window's DPI. Fonts and the major
/// regions use these accessors, so a DPI change re-lays out correctly.
static DPI: AtomicI32 = AtomicI32::new(96);

fn dscale_at(v: i32, dpi: i32) -> i32 {
    (v * dpi + 48) / 96
}

fn dscale(v: i32) -> i32 {
    dscale_at(v, DPI.load(Ordering::Relaxed))
}

fn row_h() -> i32 {
    metrics::metrics_for(DPI.load(Ordering::Relaxed)).row_h
}
fn tab_h() -> i32 {
    metrics::metrics_for(DPI.load(Ordering::Relaxed)).tab_h
}
fn nav_h() -> i32 {
    metrics::metrics_for(DPI.load(Ordering::Relaxed)).nav_h
}
fn cmd_h() -> i32 {
    metrics::metrics_for(DPI.load(Ordering::Relaxed)).cmd_h
}
fn bar_h() -> i32 {
    nav_h() + cmd_h()
}
fn status_h() -> i32 {
    metrics::metrics_for(DPI.load(Ordering::Relaxed)).status_h
}
fn preview_w() -> i32 {
    metrics::metrics_for(DPI.load(Ordering::Relaxed)).preview_w
}
fn sidebar_w() -> i32 {
    metrics::metrics_for(DPI.load(Ordering::Relaxed)).sidebar_w
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ViewMode {
    Details,
    Icons,
    Treemap,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SortKey {
    Name,
    Size,
    Date,
    Type,
}

#[derive(Clone, Copy, Debug)]
struct ViewPrefs {
    group: bool,
    sort: SortKey,
    asc: bool,
    view: ViewMode,
}

impl Default for ViewPrefs {
    fn default() -> Self {
        ViewPrefs {
            group: true,
            sort: SortKey::Name,
            asc: true,
            view: ViewMode::Details,
        }
    }
}

#[derive(Clone)]
struct Entry {
    name: String,
    path: PathBuf,
    is_dir: bool,
    size: u64,
    allocated: Option<u64>,
    modified_local: i64,
    group: DateGroup,
    /// Windows' type name ("Text Document").
    kind: String,
}

#[derive(Clone, Default)]
struct Selection {
    focused: Option<usize>,
    anchor: Option<usize>,
    selected: HashSet<usize>,
}

impl Selection {
    fn clear(&mut self) {
        self.focused = None;
        self.anchor = None;
        self.selected.clear();
    }
    fn is_selected(&self, i: usize) -> bool {
        self.selected.contains(&i)
    }
    fn focused(&self) -> Option<usize> {
        self.focused
    }
    fn count(&self) -> usize {
        self.selected.len()
    }
    fn indices(&self) -> Vec<usize> {
        let mut v: Vec<usize> = self.selected.iter().copied().collect();
        v.sort_unstable();
        v
    }
    fn single(&mut self, i: usize) {
        self.clear();
        self.selected.insert(i);
        self.focused = Some(i);
        self.anchor = Some(i);
    }
    fn click(&mut self, i: usize, ctrl: bool, shift: bool, len: usize) {
        if len == 0 {
            return;
        }
        let i = i.min(len - 1);
        if shift {
            let a = self.anchor.unwrap_or(i).min(len - 1);
            if !ctrl {
                self.selected.clear();
            }
            for k in a.min(i)..=a.max(i) {
                self.selected.insert(k);
            }
            self.focused = Some(i);
        } else if ctrl {
            if !self.selected.remove(&i) {
                self.selected.insert(i);
            }
            self.focused = Some(i);
            self.anchor = Some(i);
        } else {
            self.single(i);
        }
    }
    fn move_by(&mut self, delta: i32, extend: bool, len: usize) {
        if len == 0 {
            self.clear();
            return;
        }
        let cur = self.focused.unwrap_or(0) as i32;
        let next = (cur + delta).clamp(0, len as i32 - 1) as usize;
        if extend {
            let a = self.anchor.unwrap_or(next);
            self.selected.clear();
            for k in a.min(next)..=a.max(next) {
                self.selected.insert(k);
            }
            self.focused = Some(next);
        } else {
            self.single(next);
        }
    }
    fn select_all(&mut self, len: usize) {
        self.selected = (0..len).collect();
        self.focused = (len > 0).then_some(0);
        self.anchor = self.focused;
    }
    fn retain(&mut self, len: usize) {
        self.selected.retain(|&i| i < len);
        if self.focused.is_some_and(|i| i >= len) {
            self.focused = if len == 0 { None } else { Some(len - 1) };
        }
    }
}

struct Pane {
    path: PathBuf,
    /// True when the pane shows the home page instead of a folder listing.
    home: bool,
    raw: Vec<Entry>,
    entries: Vec<Entry>,
    groups: Vec<(DateGroup, usize, usize)>,
    sel: Selection,
    scroll: usize,
    filter: String,
    prefs: ViewPrefs,
    history: Vec<PathBuf>,
    hist_pos: usize,
    listing_request: u64,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    loading: bool,
    reselect: Option<PathBuf>,
}

impl Pane {
    fn new(path: PathBuf) -> Pane {
        Pane {
            path: path.clone(),
            home: false,
            raw: Vec::new(),
            entries: Vec::new(),
            groups: Vec::new(),
            sel: Selection::default(),
            scroll: 0,
            filter: String::new(),
            prefs: ViewPrefs::default(),
            history: vec![path],
            hist_pos: 0,
            listing_request: 0,
            cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            loading: false,
            reselect: None,
        }
    }

    fn new_home() -> Pane {
        let mut p = Pane::new(PathBuf::new());
        p.home = true;
        p
    }
}

struct Tab {
    panes: [Pane; 2],
    active: usize,
    dual: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum Action {
    Tab(usize),
    NewTab,
    Back,
    Forward,
    Up,
    Refresh,
    Go,
    ToggleView,
    ToggleDual,
    TogglePreview,
    ToggleTheme,
    Sort(usize, SortKey),
    SortCycle,
    Storage,
    More,
    Cut,
    Paste,
    Rename,
    Bookmark(usize),
    AddBookmark,
    Crumb(usize, PathBuf),
    CloseTab(usize),
    NewFolder,
    Delete,
    Copy,
    Row(usize, usize),
    Group(usize, DateGroup),
    TreeCell(usize, usize),
    ScrollPage(usize, i32),
    /// Sidebar home button.
    Home,
    /// Navigate the active pane to an arbitrary path (home cards, drives).
    OpenPath(PathBuf),
    /// Show the address field over the breadcrumb strip (edit path on demand).
    EditPath,
    /// Cycle the selectable theme accent.
    CycleAccent,
    /// Toggle a home quick-access category pin (index into the fixed order).
    TogglePin(usize),
    /// Re-enable all hidden quick-access categories.
    RestorePins,
    /// Open a file with the shell (recent files list).
    OpenFile(PathBuf),
    /// Opt in/out of the local recent-files list (applied outside the lock).
    ToggleRecent,
    /// Open the Windows Recycle Bin.
    RecycleBin,
}

struct Hit {
    rect: RECT,
    action: Action,
}

struct DragState {
    paths: Vec<PathBuf>,
    start: POINT,
    active: bool,
    target: Option<PathBuf>,
    move_hint: bool,
}

struct Button {
    rect: RECT,
    action: Action,
    label: String,
    icon: Option<icons::Glyph>,
    show_label: bool,
}

struct Fonts {
    body: HFONT,
    small: HFONT,
    tiny: HFONT,
    title: HFONT,
    mono: HFONT,
}

enum Completion {
    Listing {
        tab: usize,
        pane: usize,
        request: u64,
        path: PathBuf,
        entries: Vec<Entry>,
        error: Option<String>,
    },
    Preview {
        request: u64,
        path: PathBuf,
        text: String,
        binary: bool,
    },
    /// Progress event from a background copy/move job (fileops engine).
    OpEvent(fileops::Progress),
    /// Completed transfers of a finished job, with destination identities
    /// captured by the forwarder thread; the single source for undo records.
    OpReport(Vec<JournalEntry>),
    /// The background job thread has exited; refresh listings.
    OpFinished,
    /// Refreshed home page data computed on a worker thread.
    HomeData(Vec<home::QuickAccess>, Vec<home::DriveUsage>),
}

/// One completed transfer, as delivered by the job's forwarder thread.
struct JournalEntry {
    src: PathBuf,
    dst: PathBuf,
    identity: undo::Identity,
    manifest: Option<Vec<(PathBuf, undo::Identity)>>,
    is_move: bool,
}

/// Maps a journal entry to its undo record. Move vs copy is decided by the
/// job kind, not the per-file outcome: the engine cannot distinguish a
/// same-volume rename from a copy in the outcome enum.
fn journal_record(e: &JournalEntry) -> undo::OpRecord {
    if e.is_move {
        undo::OpRecord::Move {
            src: e.src.clone(),
            dst: e.dst.clone(),
            identity: e.identity,
            manifest: e.manifest.clone(),
        }
    } else {
        undo::OpRecord::Copy {
            src: e.src.clone(),
            dst: e.dst.clone(),
            identity: e.identity,
        }
    }
}

/// Maps one engine commit to its undo journal entry. The identity and
/// manifest were captured by the engine at commit time on the worker
/// thread, so a user replacement made while a later file transfers cannot
/// authorize its own deletion (review must-fix: delayed identity capture).
fn journal_entry_from_committed(c: &fileops::Committed, is_move: bool) -> JournalEntry {
    JournalEntry {
        src: c.src.clone(),
        dst: c.dst.clone(),
        identity: c.identity,
        manifest: c.manifest.clone(),
        is_move,
    }
}

/// A modal/shell action that must run outside the App lock (they pump Windows
/// messages and would otherwise re-enter the locked WndProc).
enum PendingOp {
    Delete(Vec<PathBuf>),
    /// Delete without the Recycle Bin (Shift+Delete).
    DeleteForever(Vec<PathBuf>),
    Copy(Vec<PathBuf>, PathBuf),
    Move(Vec<PathBuf>, PathBuf),
    NewFolder(PathBuf),
    Rename(PathBuf, PathBuf),
    Open(PathBuf),
    Undo,
    Help,
    /// The classic Windows menu, for shell extensions.
    ShellMenu {
        folder: PathBuf,
        paths: Vec<PathBuf>,
        at: POINT,
        extended: bool,
    },
    Properties(PathBuf, Vec<PathBuf>),
    OpenWith(PathBuf),
    ShowInWindows(PathBuf),
    CopyPath(Vec<PathBuf>),
    RecycleBin,
}

const M_OPEN: usize = 1;
const M_OPEN_TAB: usize = 2;
const M_COPY: usize = 3;
const M_CUT: usize = 4;
const M_PASTE: usize = 5;
const M_RENAME: usize = 6;
const M_DELETE: usize = 7;
const M_NEW: usize = 8;
const M_REFRESH: usize = 9;
const M_DELETE_FOREVER: usize = 10;
const M_OPEN_WITH: usize = 11;
const M_FAVORITE: usize = 12;
const M_COPY_PATH: usize = 13;
const M_SHOW_IN_WINDOWS: usize = 14;
const M_PROPERTIES: usize = 15;
const M_MORE: usize = 16;
const M_SORT_NAME: usize = 17;
const M_SORT_DATE: usize = 18;
const M_SORT_TYPE: usize = 19;
const M_SORT_SIZE: usize = 20;
const M_SORT_ASC: usize = 21;
const M_SORT_DESC: usize = 22;
const M_GROUP: usize = 23;
const M_VIEW_DETAILS: usize = 24;
const M_VIEW_ICONS: usize = 25;
const M_VIEW_TREEMAP: usize = 26;

/// What the right-click menu is about.
#[derive(Clone, Default)]
struct MenuCtx {
    has_sel: bool,
    sel_is_dir: bool,
    can_paste: bool,
    on_home: bool,
    /// Shift was held when the menu opened.
    shift: bool,
    /// `None` when the selection cannot be a favourite (not a folder, or a
    /// built-in one), else whether it is one already.
    favorite: Option<bool>,
    selected: Vec<PathBuf>,
    prefs: ViewPrefs,
}

/// The right-click menu for a selection or for a folder's background.
fn context_model(c: &MenuCtx) -> menu::Model {
    use icons::Glyph;
    use menu::Item;
    let item = |id, label: &str, key, glyph| Item::new(id, label, key, Some(glyph));
    let paste = item(M_PASTE, "Paste", 'P', Glyph::Paste)
        .hint("Ctrl+V")
        .disabled(!c.can_paste);
    let new_folder = item(M_NEW, "New folder", 'N', Glyph::NewFolder).hint("F7");
    let refresh = item(M_REFRESH, "Refresh", 'F', Glyph::Refresh);
    let more = item(M_MORE, "More options", 'I', Glyph::MoreHorizontal);
    let copy_path = item(M_COPY_PATH, "Copy path", 'Y', Glyph::Link).hint("Ctrl+Shift+C");
    let in_windows = item(
        M_SHOW_IN_WINDOWS,
        "Show in Windows File Explorer",
        'W',
        Glyph::External,
    );
    let properties = item(M_PROPERTIES, "Properties", 'R', Glyph::Info).hint("Alt+Enter");
    let mut actions = Vec::new();
    let mut items = Vec::new();
    if c.has_sel {
        actions.push(item(M_CUT, "Cut", 'T', Glyph::Cut));
        actions.push(item(M_COPY, "Copy", 'C', Glyph::Copy));
        if c.can_paste {
            actions.push(paste.clone());
        }
        actions.push(item(M_RENAME, "Rename", 'M', Glyph::Rename));
        // With Shift held, Delete means delete for good, as in Windows.
        actions.push(if c.shift {
            item(M_DELETE_FOREVER, "Delete", 'D', Glyph::TrashForever)
                .hint("permanently")
                .danger()
        } else {
            item(M_DELETE, "Delete", 'D', Glyph::Trash)
        });

        items.push(item(M_OPEN, "Open", 'O', Glyph::Open).hint("Enter"));
        if c.sel_is_dir {
            items.push(item(M_OPEN_TAB, "Open in new tab", 'B', Glyph::NewTab));
        } else {
            items.push(item(M_OPEN_WITH, "Open with…", 'H', Glyph::OpenWith));
        }
        items.push(Item::separator());
        match c.favorite {
            Some(false) => items.push(item(M_FAVORITE, "Add to favorites", 'A', Glyph::Star)),
            Some(true) => items.push(item(M_FAVORITE, "Remove from favorites", 'A', Glyph::Star)),
            None => {}
        }
        items.push(copy_path);
        items.push(in_windows);
        items.push(Item::separator());
        items.push(
            item(
                M_DELETE_FOREVER,
                "Delete permanently",
                'E',
                Glyph::TrashForever,
            )
            .hint("Shift+Del")
            .danger(),
        );
        items.push(new_folder);
        items.push(refresh);
        items.push(Item::separator());
        items.push(properties);
        items.push(Item::separator());
        items.push(more);
    } else if c.on_home {
        items.push(refresh);
    } else {
        let p = c.prefs;
        let check = |id, label: &str, key, on: bool| Item::new(id, label, key, None).checked(on);
        items.push(new_folder);
        items.push(paste);
        items.push(refresh);
        items.push(Item::separator());
        items.push(Item::new(0, "Sort by", 'S', Some(Glyph::Sort)).sub(vec![
            check(M_SORT_NAME, "Name", 'N', p.sort == SortKey::Name),
            check(M_SORT_DATE, "Date modified", 'M', p.sort == SortKey::Date),
            check(M_SORT_TYPE, "Type", 'T', p.sort == SortKey::Type),
            check(M_SORT_SIZE, "Size", 'S', p.sort == SortKey::Size),
            Item::separator(),
            check(M_SORT_ASC, "Ascending", 'A', p.asc),
            check(M_SORT_DESC, "Descending", 'D', !p.asc),
            Item::separator(),
            check(M_GROUP, "Group by date", 'G', p.group).hint("Ctrl+G"),
        ]));
        items.push(Item::new(0, "View", 'V', Some(Glyph::Grid)).sub(vec![
            check(M_VIEW_DETAILS, "Details", 'D', p.view == ViewMode::Details),
            check(M_VIEW_ICONS, "Icons", 'I', p.view == ViewMode::Icons),
            check(M_VIEW_TREEMAP, "Treemap", 'T', p.view == ViewMode::Treemap),
        ]));
        items.push(Item::separator());
        items.push(copy_path);
        items.push(in_windows);
        items.push(properties);
        items.push(Item::separator());
        items.push(more);
    }
    menu::Model { actions, items }
}

impl PendingOp {
    fn describe(&self) -> String {
        match self {
            PendingOp::Delete(v) => format!("Send {} item(s) to the Recycle Bin?", v.len()),
            PendingOp::DeleteForever(v) => permanent_question(v),
            PendingOp::Copy(v, d) => format!("Copy {} item(s) to '{}'?", v.len(), d.display()),
            PendingOp::Move(v, d) => format!("Move {} item(s) to '{}'?", v.len(), d.display()),
            PendingOp::NewFolder(d) => format!("Create a new folder in '{}'?", d.display()),
            PendingOp::Rename(a, b) => {
                format!("Rename '{}' to '{}'?", a.display(), b.display())
            }
            PendingOp::Open(p) => format!("Open '{}'?", p.display()),
            PendingOp::Undo => "Undo the last operation?".to_string(),
            PendingOp::Help => "Explorer help".to_string(),
            PendingOp::ShellMenu { .. } => "Windows menu".to_string(),
            PendingOp::Properties(..) => "Properties".to_string(),
            PendingOp::OpenWith(p) => format!("Open '{}' with", p.display()),
            PendingOp::ShowInWindows(p) => format!("Show '{}' in Windows", p.display()),
            PendingOp::CopyPath(_) => "Copy path".to_string(),
            PendingOp::RecycleBin => "Recycle Bin".to_string(),
        }
    }
}

/// Names listed in the question before "and N more".
const NAMED: usize = 10;

fn permanent_question(paths: &[PathBuf]) -> String {
    let name = |p: &PathBuf| {
        p.file_name()
            .unwrap_or(p.as_os_str())
            .to_string_lossy()
            .into_owned()
    };
    let what = match paths {
        [one] => format!("Permanently delete '{}'?", name(one)),
        _ => {
            let mut list: Vec<String> = paths.iter().take(NAMED).map(name).collect();
            if paths.len() > NAMED {
                list.push(format!("and {} more", paths.len() - NAMED));
            }
            format!(
                "Permanently delete these {} items?\n\n{}",
                paths.len(),
                list.join("\n")
            )
        }
    };
    format!("{what}\n\nFolders are deleted with everything in them. This cannot be undone.")
}

fn delete_op(paths: Vec<PathBuf>, permanent: bool) -> PendingOp {
    if permanent {
        PendingOp::DeleteForever(paths)
    } else {
        PendingOp::Delete(paths)
    }
}

static OP_BUSY: AtomicBool = AtomicBool::new(false);

struct Shared {
    done: Mutex<Vec<Completion>>,
}

#[derive(Clone)]
struct SavedTab {
    left: PathBuf,
    right: PathBuf,
    active: usize,
    dual: bool,
}

#[derive(Clone, Default)]
struct SavedState {
    tabs: Vec<SavedTab>,
    active_tab: usize,
    bookmarks: Vec<PathBuf>,
    prefs: HashMap<PathBuf, ViewPrefs>,
}

/// Directory holding persisted app data (journal, pins, recent, accent).
fn state_dir() -> PathBuf {
    state_path()
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(std::env::temp_dir)
}

fn load_accent() -> usize {
    std::fs::read_to_string(state_dir().join("accent.txt"))
        .ok()
        .and_then(|t| t.trim().parse::<usize>().ok())
        .unwrap_or(0)
        .min(3)
}

/// Persists the accent if changed. Runs outside the App lock (file I/O).
fn save_accent_if_dirty() {
    let (dirty, accent) = {
        let Some(app) = APP.get() else { return };
        let mut a = app.lock().unwrap();
        if !a.accent_dirty {
            return;
        }
        a.accent_dirty = false;
        (true, a.accent)
    };
    if dirty {
        let _ = std::fs::write(state_dir().join("accent.txt"), accent.to_string());
    }
}

fn state_path() -> PathBuf {
    std::env::var_os("LYFE_EXPLORER_STATE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join("LyfeOS")
                .join("Explorer")
                .join("state.txt")
        })
}

fn default_bookmarks() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        v.push(home.clone());
        for name in [
            "Desktop",
            "Downloads",
            "Documents",
            "Pictures",
            "Music",
            "Videos",
        ] {
            let p = home.join(name);
            if p.is_dir() {
                v.push(p);
            }
        }
    }
    for d in ["C:\\", "D:\\"] {
        let p = PathBuf::from(d);
        if p.exists() {
            v.push(p);
        }
    }
    v
}

fn load_saved_state(path: &Path) -> SavedState {
    let mut s = SavedState::default();
    let Ok(text) = std::fs::read_to_string(path) else {
        return s;
    };
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f.first().copied() {
            Some("active") if f.len() >= 2 => s.active_tab = f[1].parse().unwrap_or(0),
            Some("tab") if f.len() >= 5 => s.tabs.push(SavedTab {
                active: f[1].parse().unwrap_or(0),
                dual: f[2] == "1",
                left: PathBuf::from(f[3]),
                right: PathBuf::from(f[4]),
            }),
            Some("bookmark") if f.len() >= 2 => s.bookmarks.push(PathBuf::from(f[1])),
            Some("pref") if f.len() >= 6 => {
                s.prefs.insert(
                    PathBuf::from(f[1]),
                    ViewPrefs {
                        group: f[2] == "1",
                        sort: match f[3] {
                            "1" => SortKey::Size,
                            "2" => SortKey::Date,
                            "3" => SortKey::Type,
                            _ => SortKey::Name,
                        },
                        asc: f[4] == "1",
                        view: if f[5] == "1" {
                            ViewMode::Treemap
                        } else {
                            ViewMode::Details
                        },
                    },
                );
            }
            _ => {}
        }
    }
    s
}

fn save_saved_state(path: &Path, s: &SavedState) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut out = String::new();
    out.push_str(&format!("active\t{}\n", s.active_tab));
    for t in &s.tabs {
        out.push_str(&format!(
            "tab\t{}\t{}\t{}\t{}\n",
            t.active,
            t.dual as u8,
            t.left.display(),
            t.right.display()
        ));
    }
    for b in &s.bookmarks {
        out.push_str(&format!("bookmark\t{}\n", b.display()));
    }
    for (p, v) in &s.prefs {
        let sort = match v.sort {
            SortKey::Name => 0,
            SortKey::Size => 1,
            SortKey::Date => 2,
            SortKey::Type => 3,
        };
        out.push_str(&format!(
            "pref\t{}\t{}\t{}\t{}\t{}\n",
            p.display(),
            v.group as u8,
            sort,
            v.asc as u8,
            (v.view == ViewMode::Treemap) as u8
        ));
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, out)?;
    std::fs::rename(tmp, path)
}

struct App {
    hwnd: HWND,
    edit: HWND,
    filter_edit: HWND,
    tabs: Vec<Tab>,
    active_tab: usize,
    preview: bool,
    dark: bool,
    /// System high-contrast colors, when that mode is on.
    contrast: Option<Theme>,
    collapsed: HashSet<DateGroup>,
    engine: Option<ExplorerStorage>,
    status: String,
    client: RECT,
    edit_rect: RECT,
    filter_rect: RECT,
    /// Breadcrumb strip in the navigation row (active pane path, clickable).
    crumb_rect: RECT,
    /// Whether the address EDIT is shown over the breadcrumb strip.
    edit_visible: bool,
    /// Selectable theme accent index (0 = Cobalt default).
    accent: usize,
    accent_dirty: bool,
    /// Asynchronous native shell icon cache (extraction on worker threads).
    icons: shellicons::IconCache,
    /// Home page data (refreshed off the UI thread).
    home_cards: Vec<home::QuickAccess>,
    home_drives: Vec<home::DriveUsage>,
    pins: home::PinConfig,
    pins_dirty: bool,
    recent: Option<home::RecentFiles>,
    pending_recent: Vec<PathBuf>,
    recent_toggle: Option<bool>,
    recent_on: bool,
    /// Cached recent items (items() does disk checks; never call it in paint).
    recent_items: Vec<PathBuf>,
    home_refreshing: std::sync::Arc<std::sync::atomic::AtomicBool>,
    buttons: Vec<Button>,
    tab_hits: Vec<Button>,
    hits: Vec<Hit>,
    fonts: Fonts,
    shared: std::sync::Arc<Shared>,
    next_request: u64,
    sync: bool,
    preview_request: u64,
    preview_text: String,
    preview_path: Option<PathBuf>,
    preview_binary: bool,
    pending_address: bool,
    pending_filter: bool,
    pending_focus_edit: bool,
    pending_focus_filter: bool,
    pending_focus_main: bool,
    pending_geometry: bool,
    address_override: Option<String>,
    pending: Option<PendingOp>,
    clipboard: Option<(Vec<PathBuf>, bool)>,
    rename_target: Option<PathBuf>,
    state_path: PathBuf,
    bookmarks: Vec<PathBuf>,
    folder_prefs: HashMap<PathBuf, ViewPrefs>,
    hover_action: Option<Action>,
    drag: Option<DragState>,
    /// Cancellation token of the running background copy/move job, if any.
    op_cancel: Option<fileops::CancellationToken>,
    /// Set by the forwarder thread when the running job has fully finished
    /// (used by the bounded shutdown wait).
    op_done: Option<std::sync::Arc<AtomicBool>>,
    /// Whether the running job is a move (for undo journal records).
    op_is_move: bool,
    /// Completed operations waiting to be appended to the undo journal
    /// (flushed to disk outside the App lock).
    pending_journal: Vec<undo::OpRecord>,
    journal: Option<undo::UndoJournal>,
    thumbs: Option<std::sync::Arc<thumbs::ThumbCache>>,
}

static APP: OnceLock<Mutex<App>> = OnceLock::new();

// ---------------------------------------------------------------------------
// Time and formatting
// ---------------------------------------------------------------------------

fn local_now() -> i64 {
    let mut ft = FileTime::default();
    unsafe { GetSystemTimeAsFileTime(&mut ft) };
    local_of(ft.value())
}

fn local_of(ft: i64) -> i64 {
    let src = FileTime {
        low: ft as u32,
        high: (ft >> 32) as u32,
    };
    let mut out = FileTime::default();
    let ok = unsafe { FileTimeToLocalFileTime(&src, &mut out) } != 0;
    if ok {
        out.value()
    } else {
        ft
    }
}

fn system_time_to_ft(t: std::time::SystemTime) -> i64 {
    const EPOCH_FT: i64 = 11_644_473_600 * 10_000_000;
    match t.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => EPOCH_FT + d.as_secs() as i64 * 10_000_000 + d.subsec_nanos() as i64 / 100,
        Err(e) => {
            // Time before 1970: keep it instead of collapsing to the epoch.
            let d = e.duration();
            EPOCH_FT - d.as_secs() as i64 * 10_000_000 - d.subsec_nanos() as i64 / 100
        }
    }
}

fn format_date(local_ft: i64) -> String {
    if local_ft <= 0 {
        return String::new();
    }
    let ft = FileTime {
        low: local_ft as u32,
        high: (local_ft >> 32) as u32,
    };
    let mut st = SystemTime::default();
    if unsafe { FileTimeToSystemTime(&ft, &mut st) } == 0 {
        return String::new();
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        st.year, st.month, st.day, st.hour, st.minute
    )
}

fn fmt_size(v: u64) -> String {
    const UNITS: [&str; 7] = ["B", "KB", "MB", "GB", "TB", "PB", "EB"];
    let mut f = v as f64;
    let mut i = 0;
    while f >= 1024.0 && i < UNITS.len() - 1 {
        f /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{v} B")
    } else {
        format!("{f:.1} {}", UNITS[i])
    }
}

fn short_path(p: &Path) -> String {
    p.display().to_string()
}

/// Clickable breadcrumb segments: drive/root first, then each component.
/// Shell icon cache key for a listing entry.
fn icon_key(e: &Entry) -> shellicons::IconKey {
    let ext = e
        .path
        .extension()
        .map(|x| x.to_string_lossy().into_owned())
        .unwrap_or_default();
    shellicons::IconKey::new(&ext, e.is_dir)
}

fn crumbs(path: &Path) -> Vec<(String, PathBuf)> {
    use std::path::Component;
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    let mut cur = PathBuf::new();
    for c in path.components() {
        cur.push(c.as_os_str());
        match c {
            Component::Prefix(_) => {
                out.push((c.as_os_str().to_string_lossy().into_owned(), cur.clone()));
            }
            Component::RootDir => {
                if let Some(last) = out.last_mut() {
                    last.0.push('\\');
                    last.1 = cur.clone();
                } else {
                    out.push(("\\".to_string(), cur.clone()));
                }
            }
            Component::Normal(s) => {
                out.push((s.to_string_lossy().into_owned(), cur.clone()));
            }
            _ => {}
        }
    }
    if out.is_empty() {
        out.push((path.display().to_string(), path.to_path_buf()));
    }
    out
}

/// Pane rectangles for the current dual/single and preview state. Pure so the
/// layout can be tested without a window.
fn pane_rects(client: RECT, dual: bool, preview: bool) -> [RECT; 2] {
    let preview_w = if preview { preview_w() + 8 } else { 0 };
    // Inside the content card, above the status bar.
    let area = RECT::new(
        sidebar_w() + 8,
        tab_h() + bar_h(),
        (client.w() - sidebar_w() - 24).max(0),
        (client.h() - tab_h() - bar_h() - status_h() - 9).max(0),
    );
    let usable = (area.w() - preview_w).max(0);
    let gap = 8;
    let width = if dual {
        ((usable - gap) / 2).max(0)
    } else {
        usable
    };
    [
        RECT::new(area.left, area.top, width, area.h()),
        RECT::new(
            area.left + if dual { width + gap } else { 0 },
            area.top,
            if dual { width } else { 0 },
            area.h(),
        ),
    ]
}

// ---------------------------------------------------------------------------
// Entries and grouping
// ---------------------------------------------------------------------------

fn list_entries(path: &Path) -> (Vec<Entry>, Option<String>) {
    let now = local_now();
    let rd = match std::fs::read_dir(path) {
        Ok(rd) => rd,
        Err(e) => return (Vec::new(), Some(format!("Cannot list: {e}"))),
    };
    let mut entries = Vec::new();
    let mut error = None;
    let mut kinds = shellicons::TypeNames::default();
    for item in rd {
        let Ok(item) = item else {
            error = Some("Some entries could not be read".to_string());
            continue;
        };
        let p = item.path();
        let md = match std::fs::symlink_metadata(&p) {
            Ok(m) => m,
            Err(e) => {
                error = Some(format!("Skipped {}: {e}", p.display()));
                continue;
            }
        };
        let is_dir = md.file_type().is_dir();
        let modified = md
            .modified()
            .ok()
            .map(system_time_to_ft)
            .map(local_of)
            .unwrap_or(0);
        let group = date_group(modified, now, 0, 0);
        let kind = kinds.name(&p, is_dir);
        entries.push(Entry {
            kind,
            name: item.file_name().to_string_lossy().into_owned(),
            path: p,
            is_dir,
            size: md.len(),
            allocated: None,
            modified_local: modified,
            group,
        });
    }
    (entries, error)
}

fn group_entries(entries: &[Entry]) -> Vec<(DateGroup, usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    while start < entries.len() {
        let group = entries[start].group;
        let mut end = start + 1;
        while end < entries.len() && entries[end].group == group {
            end += 1;
        }
        out.push((group, start, end - start));
        start = end;
    }
    out
}

/// Semantic treemap category: folder, document, media, code, other.
fn category_of(e: &Entry) -> usize {
    if e.is_dir {
        return 0;
    }
    let ext = std::path::Path::new(&e.name)
        .extension()
        .map(|x| x.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "md" | "txt" | "pdf" | "doc" | "docx" | "rtf" | "csv" | "tsv" | "xls" | "xlsx" | "ppt"
        | "pptx" | "json" | "xml" | "log" => 1,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "mp3" | "wav" | "flac"
        | "mp4" | "mkv" | "mov" | "avi" => 2,
        "rs" | "js" | "ts" | "tsx" | "jsx" | "toml" | "yaml" | "yml" | "html" | "css" | "py"
        | "c" | "h" | "cpp" | "go" | "java" | "sh" | "ps1" | "bat" | "sql" => 3,
        _ => 4,
    }
}

// ---------------------------------------------------------------------------
// GDI helpers
// ---------------------------------------------------------------------------

struct Gdi {
    hdc: HDC,
    brushes: Vec<(u32, HBRUSH)>,
}

impl Gdi {
    fn new(hdc: HDC) -> Gdi {
        Gdi {
            hdc,
            brushes: Vec::new(),
        }
    }
    fn brush(&mut self, color: u32) -> HBRUSH {
        if let Some((_, b)) = self.brushes.iter().find(|(c, _)| *c == color) {
            return *b;
        }
        let b = unsafe { CreateSolidBrush(color) };
        self.brushes.push((color, b));
        b
    }
    fn fill(&mut self, r: RECT, color: u32) {
        let b = self.brush(color);
        unsafe {
            FillRect(self.hdc, &r, b);
        }
    }
    fn frame(&mut self, r: RECT, color: u32) {
        let b = self.brush(color);
        unsafe {
            FrameRect(self.hdc, &r, b);
        }
    }
    fn text(&mut self, r: RECT, s: &str, font: HFONT, color: u32, fmt: u32) {
        let w = wide(s);
        let mut rect = r;
        unsafe {
            SelectObject(self.hdc, font);
            SetTextColor(self.hdc, color);
            SetBkMode(self.hdc, TRANSPARENT);
            DrawTextW(self.hdc, w.as_ptr(), -1, &mut rect, fmt);
        }
    }

    fn text_width(&mut self, s: &str, font: HFONT) -> i32 {
        let w = wide(s);
        let mut rect = RECT::new(0, 0, 0, 0);
        unsafe {
            SelectObject(self.hdc, font);
            DrawTextW(
                self.hdc,
                w.as_ptr(),
                -1,
                &mut rect,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
        rect.w()
    }

    /// Filled rounded rectangle (radius in pixels, already DPI-scaled by caller).
    fn fill_round(&mut self, r: RECT, radius: i32, color: u32) {
        let brush = self.brush(color);
        let edge = color;
        unsafe {
            let old_b = SelectObject(self.hdc, brush);
            let pen = CreatePen(PS_SOLID, 1, edge);
            let old_p = SelectObject(self.hdc, pen);
            RoundRect(
                self.hdc,
                r.left,
                r.top,
                r.right,
                r.bottom,
                radius * 2,
                radius * 2,
            );
            SelectObject(self.hdc, old_p);
            DeleteObject(pen);
            SelectObject(self.hdc, old_b);
        }
    }

    /// Rounded rectangle outline.
    fn frame_round(&mut self, r: RECT, radius: i32, color: u32) {
        unsafe {
            let pen = CreatePen(PS_SOLID, 1, color);
            let old_p = SelectObject(self.hdc, pen);
            let old_b = SelectObject(self.hdc, GetStockObject(NULL_BRUSH));
            RoundRect(
                self.hdc,
                r.left,
                r.top,
                r.right,
                r.bottom,
                radius * 2,
                radius * 2,
            );
            SelectObject(self.hdc, old_b);
            SelectObject(self.hdc, old_p);
            DeleteObject(pen);
        }
    }

    /// Draws a cached native shell icon handle (HICON as usize) centered in r.
    fn hicon(&mut self, r: RECT, handle: usize, size: i32) {
        if handle == 0 {
            return;
        }
        let x = r.left + (r.w() - size) / 2;
        let y = r.top + (r.h() - size) / 2;
        unsafe {
            DrawIconEx(self.hdc, x, y, handle as isize, size, size, 0, 0, 0x0003);
        }
    }
}

impl Drop for Gdi {
    fn drop(&mut self) {
        for (_, b) in self.brushes.drain(..) {
            unsafe {
                DeleteObject(b);
            }
        }
    }
}

/// Reads a bounded preview off the UI thread. Cloud placeholders are not
/// hydrated here: only the first 32 KiB of an existing local file is read.
fn read_preview(path: &Path) -> (String, bool) {
    use std::io::Read;
    let mut buf = vec![0u8; 32 * 1024];
    let n = std::fs::File::open(path)
        .and_then(|mut f| f.read(&mut buf))
        .unwrap_or(0);
    buf.truncate(n);
    if buf.contains(&0) {
        return (
            format!("Binary file\n\n{}\n\n{n} bytes shown", path.display()),
            true,
        );
    }
    let text = String::from_utf8_lossy(&buf);
    let mut out = String::new();
    for line in text.lines().take(60) {
        out.push_str(line);
        out.push('\n');
    }
    (out, false)
}

/// Preview read backed by the on-disk thumbnail cache. Cached bytes are
/// [binary_flag, utf8 text...]. Runs on a worker thread; cache misses fall
/// through to read_preview and populate the cache.
fn read_preview_cached(cache: Option<&thumbs::ThumbCache>, path: &Path) -> (String, bool) {
    let meta = std::fs::metadata(path).ok();
    let (modified, size) = meta
        .as_ref()
        .map(|m| (m.modified().map(system_time_to_ft).unwrap_or(0), m.len()))
        .unwrap_or((0, 0));
    if let Some(c) = cache {
        if meta.is_some() {
            if let Some(bytes) = c.get(path, modified, size) {
                if let Some((&flag, rest)) = bytes.split_first() {
                    return (String::from_utf8_lossy(rest).into_owned(), flag != 0);
                }
            }
        }
    }
    let (text, binary) = read_preview(path);
    // Never cache a failed read (empty non-binary result): a transient error
    // must not become a persistent blank preview.
    if text.is_empty() && !binary {
        return (text, binary);
    }
    if let Some(c) = cache {
        if meta.is_some() {
            let mut bytes = Vec::with_capacity(text.len() + 1);
            bytes.push(binary as u8);
            bytes.extend_from_slice(text.as_bytes());
            let _ = c.put(path, modified, size, &bytes);
        }
    }
    (text, binary)
}

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

impl App {
    fn new(
        hwnd: HWND,
        edit: HWND,
        filter_edit: HWND,
        start: PathBuf,
        sync: bool,
        restore_session: bool,
    ) -> App {
        let mut engine = None;
        let mut sizes_cached = false;
        let cache = PathBuf::from(r"D:\LyfeOS\cache\explorer-demo.snap");
        if cache.exists() {
            let mut e = StorageEngine::new();
            if e.load_cache(&cache).is_ok() {
                engine = Some(ExplorerStorage::from_engine(
                    e,
                    PathBuf::from(r"D:\LyfeOS\cache"),
                ));
                sizes_cached = true;
            }
        }
        let mut app = App {
            hwnd,
            edit,
            filter_edit,
            tabs: Vec::new(),
            active_tab: 0,
            preview: false,
            dark: false,
            contrast: None,
            collapsed: HashSet::new(),
            engine,
            status: if sizes_cached {
                "Cached folder sizes loaded".to_string()
            } else {
                String::new()
            },
            client: RECT::default(),
            edit_rect: RECT::default(),
            filter_rect: RECT::default(),
            crumb_rect: RECT::default(),
            edit_visible: false,
            accent: load_accent(),
            accent_dirty: false,
            icons: shellicons::IconCache::new(),
            home_cards: Vec::new(),
            home_drives: Vec::new(),
            pins: home::PinConfig::load(&state_dir()),
            pins_dirty: false,
            recent: Some(home::RecentFiles::load(
                &state_dir(),
                home::RecentFiles::saved_enabled(&state_dir()),
            )),
            pending_recent: Vec::new(),
            recent_toggle: None,
            recent_on: home::RecentFiles::saved_enabled(&state_dir()),
            recent_items: Vec::new(),
            home_refreshing: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            buttons: Vec::new(),
            tab_hits: Vec::new(),
            hits: Vec::new(),
            fonts: make_fonts(),
            shared: std::sync::Arc::new(Shared {
                done: Mutex::new(Vec::new()),
            }),
            next_request: 0,
            sync,
            preview_request: 0,
            preview_text: String::new(),
            preview_path: None,
            preview_binary: false,
            pending_address: false,
            pending_filter: false,
            pending_focus_edit: false,
            pending_focus_filter: false,
            pending_focus_main: false,
            pending_geometry: false,
            address_override: None,
            pending: None,
            clipboard: None,
            rename_target: None,
            state_path: state_path(),
            bookmarks: {
                let s = load_saved_state(&state_path());
                let mut v = default_bookmarks();
                for b in s.bookmarks {
                    if b.is_dir() && !v.contains(&b) {
                        v.push(b);
                    }
                }
                v
            },
            folder_prefs: load_saved_state(&state_path()).prefs,
            hover_action: None,
            drag: None,
            op_cancel: None,
            op_done: None,
            op_is_move: false,
            pending_journal: Vec::new(),
            journal: state_path()
                .parent()
                .and_then(|dir| undo::UndoJournal::new(dir).ok()),
            thumbs: {
                let dir = PathBuf::from(r"D:\LyfeOS\cache\preview-thumbs");
                let mut cache = thumbs::ThumbCache::new(&dir);
                let _ = cache.evict_lru(512, 30 * 86400);
                Some(std::sync::Arc::new(cache))
            },
        };
        // Initial home data (startup, before the App lock exists).
        app.home_cards = home::quick_access(&app.pins);
        app.home_drives = home::drives();
        if let Some(r) = &app.recent {
            app.recent_items = r.items();
        }
        let saved = load_saved_state(&app.state_path);
        if restore_session && !saved.tabs.is_empty() {
            for t in &saved.tabs {
                let left = if t.left.as_os_str().is_empty() {
                    PathBuf::new()
                } else if t.left.is_dir() {
                    t.left.clone()
                } else {
                    start.clone()
                };
                let right = if t.right.is_dir() {
                    t.right.clone()
                } else {
                    left.parent()
                        .map(|p| p.to_path_buf())
                        .unwrap_or_else(|| left.clone())
                };
                let mk = |p: PathBuf| {
                    if p.as_os_str().is_empty() {
                        Pane::new_home()
                    } else {
                        Pane::new(p)
                    }
                };
                app.tabs.push(Tab {
                    panes: [mk(left), mk(right)],
                    active: t.active.min(1),
                    dual: t.dual,
                });
            }
            app.active_tab = saved.active_tab.min(app.tabs.len() - 1);
        } else if start.as_os_str().is_empty() {
            // Fresh launch with no path: the home page is the default.
            app.tabs.push(Tab {
                panes: [Pane::new_home(), Pane::new_home()],
                active: 0,
                dual: false,
            });
        } else {
            let right = start
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| start.clone());
            app.tabs.push(Tab {
                panes: [Pane::new(start), Pane::new(right)],
                active: 0,
                dual: false,
            });
        }
        for tab in 0..app.tabs.len() {
            for pane in 0..2 {
                let path = app.tabs[tab].panes[pane].path.clone();
                if let Some(prefs) = app.folder_prefs.get(&path).copied() {
                    app.tabs[tab].panes[pane].prefs = prefs;
                }
                app.load_pane(tab, pane);
            }
        }
        app.sync_address();
        app.sync_filter();
        app.request_preview();
        unsafe {
            SendMessageW(app.edit, WM_SETFONT, app.fonts.body as WPARAM, 1);
            SendMessageW(app.filter_edit, WM_SETFONT, app.fonts.body as WPARAM, 1);
        }
        app
    }

    fn snapshot_state(&self) -> SavedState {
        SavedState {
            tabs: self
                .tabs
                .iter()
                .map(|t| SavedTab {
                    left: t.panes[0].path.clone(),
                    right: t.panes[1].path.clone(),
                    active: t.active,
                    dual: t.dual,
                })
                .collect(),
            active_tab: self.active_tab,
            bookmarks: self.bookmarks.clone(),
            prefs: self.folder_prefs.clone(),
        }
    }

    fn remember_prefs(&mut self) {
        let path = self.active_pane().path.clone();
        let prefs = self.active_pane().prefs;
        self.folder_prefs.insert(path, prefs);
    }

    fn tab(&self) -> &Tab {
        &self.tabs[self.active_tab]
    }

    fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active_tab]
    }

    fn active_pane(&self) -> &Pane {
        let t = self.tab();
        &t.panes[t.active]
    }

    fn active_pane_mut(&mut self) -> &mut Pane {
        let t = self.tab_mut();
        let a = t.active;
        &mut t.panes[a]
    }

    fn load_pane(&mut self, tab: usize, pane: usize) {
        self.request_listing(tab, pane);
    }

    /// Starts (or, in sync mode, performs) a directory listing. A newer request
    /// cancels the older one; stale completions are discarded by request id.
    fn request_listing(&mut self, tab: usize, pane: usize) {
        if self.tabs[tab].panes[pane].home {
            return;
        }
        let path = self.tabs[tab].panes[pane].path.clone();
        self.next_request += 1;
        let request = self.next_request;
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let p = &mut self.tabs[tab].panes[pane];
            p.cancel.store(true, Ordering::Relaxed);
            p.cancel = Arc::clone(&cancel);
            p.listing_request = request;
            p.loading = true;
        }
        if self.sync {
            let (entries, error) = list_entries(&path);
            self.apply_listing(tab, pane, request, path, entries, error);
        } else {
            let shared = Arc::clone(&self.shared);
            let hwnd = self.hwnd;
            std::thread::spawn(move || {
                let (entries, error) = list_entries(&path);
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                shared.done.lock().unwrap().push(Completion::Listing {
                    tab,
                    pane,
                    request,
                    path,
                    entries,
                    error,
                });
                unsafe {
                    PostMessageW(hwnd, WM_APP_ASYNC, 0, 0);
                }
            });
        }
    }

    fn apply_listing(
        &mut self,
        tab: usize,
        pane: usize,
        request: u64,
        path: PathBuf,
        entries: Vec<Entry>,
        error: Option<String>,
    ) {
        if tab >= self.tabs.len() || pane >= self.tabs[tab].panes.len() {
            return;
        }
        {
            let p = &mut self.tabs[tab].panes[pane];
            if p.listing_request != request || p.path != path {
                return;
            }
            p.loading = false;
            p.raw = entries;
        }
        if let Some(engine) = &self.engine {
            let p = &mut self.tabs[tab].panes[pane];
            for e in &mut p.raw {
                if e.allocated.is_none() {
                    e.allocated = engine.folder_size(&e.path, Metric::Physical);
                }
            }
        }
        if let Some(err) = error {
            self.status = err;
        }
        self.apply_view(tab, pane);
        {
            let p = &mut self.tabs[tab].panes[pane];
            if let Some(path) = p.reselect.take() {
                if let Some(i) = p.entries.iter().position(|e| e.path == path) {
                    p.sel.single(i);
                }
            }
        }
        if tab == self.active_tab && pane == self.tab().active {
            self.request_preview();
        }
    }

    /// Filters, sorts and groups the raw listing of one pane.
    fn apply_view(&mut self, tab: usize, pane: usize) {
        let p = &mut self.tabs[tab].panes[pane];
        let filter = p.filter.to_lowercase();
        let mut v: Vec<Entry> = p
            .raw
            .iter()
            .filter(|e| filter.is_empty() || e.name.to_lowercase().contains(&filter))
            .cloned()
            .collect();
        let (sort, asc, group) = (p.prefs.sort, p.prefs.asc, p.prefs.group);
        let rank = |g: DateGroup| DateGroup::ALL.iter().position(|&x| x == g).unwrap_or(99);
        v.sort_by(|a, b| {
            let primary = if group {
                rank(a.group).cmp(&rank(b.group))
            } else {
                std::cmp::Ordering::Equal
            };
            let key = match sort {
                SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                SortKey::Size => a
                    .allocated
                    .unwrap_or(a.size)
                    .cmp(&b.allocated.unwrap_or(b.size)),
                SortKey::Date => a.modified_local.cmp(&b.modified_local),
                SortKey::Type => a.kind.to_lowercase().cmp(&b.kind.to_lowercase()),
            };
            primary
                .then_with(|| b.is_dir.cmp(&a.is_dir))
                .then(if asc { key } else { key.reverse() })
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        p.entries = v;
        p.groups = if group {
            group_entries(&p.entries)
        } else {
            Vec::new()
        };
        let len = p.entries.len();
        p.sel.retain(len);
        p.scroll = p.scroll.min(len.saturating_sub(1));
    }

    /// Reads the selected file's preview in the background (or inline in sync
    /// mode). A newer selection supersedes an older preview request.
    fn request_preview(&mut self) {
        self.preview_request += 1;
        let request = self.preview_request;
        let Some(e) = self.selected_entry() else {
            self.preview_text.clear();
            self.preview_path = None;
            self.preview_binary = false;
            return;
        };
        if e.is_dir {
            let size = e.allocated.map(fmt_size).unwrap_or_else(|| "-".to_string());
            self.preview_text =
                format!("Folder\n\n{}\n\nSize on disk: {size}", short_path(&e.path));
            self.preview_path = Some(e.path);
            self.preview_binary = false;
            return;
        }
        if self.sync {
            let (text, binary) = read_preview(&e.path);
            self.preview_text = text;
            self.preview_binary = binary;
            self.preview_path = Some(e.path);
        } else {
            let shared = Arc::clone(&self.shared);
            let hwnd = self.hwnd;
            let path = e.path.clone();
            let thumbs = self.thumbs.clone();
            std::thread::spawn(move || {
                let (text, binary) = read_preview_cached(thumbs.as_deref(), &path);
                shared.done.lock().unwrap().push(Completion::Preview {
                    request,
                    path,
                    text,
                    binary,
                });
                unsafe {
                    PostMessageW(hwnd, WM_APP_ASYNC, 0, 0);
                }
            });
        }
    }

    fn drain_async(&mut self) {
        let items = {
            let mut q = self.shared.done.lock().unwrap();
            std::mem::take(&mut *q)
        };
        for c in items {
            match c {
                Completion::Listing {
                    tab,
                    pane,
                    request,
                    path,
                    entries,
                    error,
                } => {
                    self.apply_listing(tab, pane, request, path, entries, error);
                }
                Completion::Preview {
                    request,
                    path,
                    text,
                    binary,
                } => {
                    if request == self.preview_request {
                        self.preview_text = text;
                        self.preview_binary = binary;
                        self.preview_path = Some(path);
                    }
                }
                Completion::OpEvent(p) => self.apply_op_progress(p),
                Completion::OpReport(entries) => self.apply_op_report(entries),
                Completion::OpFinished => {
                    self.op_cancel = None;
                    self.op_done = None;
                    self.op_is_move = false;
                    self.reload_all();
                }
                Completion::HomeData(cards, drives) => {
                    self.home_cards = cards;
                    self.home_drives = drives;
                }
            }
        }
    }

    /// Applies one progress event from the background copy/move engine.
    /// Runs on the UI thread under the App lock: only in-memory state changes
    /// here (status text, queued journal records); no I/O, no message-
    /// dispatching calls.
    fn apply_op_progress(&mut self, p: fileops::Progress) {
        use fileops::Progress as P;
        match p {
            P::FileStarted { index, total, name } => {
                self.status = format!("{name} ({}/{}) - Esc to cancel", index + 1, total);
            }
            P::Bytes {
                files_done,
                files_total,
                bytes_done,
                bytes_total,
            } => {
                let pct = if bytes_total > 0 {
                    bytes_done.saturating_mul(100) / bytes_total
                } else {
                    0
                };
                self.status = format!("{files_done}/{files_total} files, {pct}% - Esc to cancel");
            }
            P::Completed { report } => {
                // Status summary only; undo records are built from the
                // handle's report in Completion::OpReport (single source of
                // truth, also covering cancelled and failed jobs).
                let mut ok = 0usize;
                let mut skipped = 0usize;
                let mut failed = 0usize;
                for (_, outcome) in &report.files {
                    match outcome {
                        fileops::Outcome::Copied(_) | fileops::Outcome::RenamedTo(_) => ok += 1,
                        fileops::Outcome::Skipped => skipped += 1,
                        fileops::Outcome::Failed(_) => failed += 1,
                    }
                }
                let mut status = format!("Done: {ok} item(s)");
                if skipped > 0 {
                    status.push_str(&format!(", {skipped} skipped"));
                }
                if failed > 0 {
                    status.push_str(&format!(", {failed} failed"));
                }
                self.status = status;
            }
            P::Failed { name, error, .. } => {
                self.status = format!("Failed: {name}: {error}");
            }
            P::Cancelled { files_done, .. } => {
                self.status = format!("Cancelled after {files_done} item(s)");
            }
            P::FileDone { .. } => {}
        }
    }

    /// Journals completed transfers as they commit. `entries` come from the
    /// forwarder thread with identities captured at commit time on the engine
    /// worker; this only pushes in-memory records (flushed outside the lock).
    fn apply_op_report(&mut self, entries: Vec<JournalEntry>) {
        let mut n = 0usize;
        for e in entries {
            n += 1;
            self.pending_journal.push(journal_record(&e));
        }
        if n > 0 {
            self.status = format!("{} - Ctrl+Z to undo", self.status);
        }
    }

    fn sync_filter(&mut self) {
        self.pending_filter = true;
    }

    fn update_filter(&mut self) {
        // GetWindowTextW sends WM_GETTEXT to the edit control, whose window
        // proc is the system edit proc; it never calls back into our WndProc,
        // so this read cannot re-enter the App lock (unlike SetWindowTextW,
        // which raises EN_CHANGE on the parent).
        let mut buf = [0u16; 512];
        let n = unsafe { GetWindowTextW(self.filter_edit, buf.as_mut_ptr(), buf.len() as i32) };
        let text = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        let tab = self.active_tab;
        let pane = self.tab().active;
        self.tabs[tab].panes[pane].filter = text;
        self.apply_view(tab, pane);
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
    }

    fn reload_all(&mut self) {
        for tab in 0..self.tabs.len() {
            for pane in 0..2 {
                {
                    let p = &mut self.tabs[tab].panes[pane];
                    p.reselect = p
                        .sel
                        .focused()
                        .and_then(|i| p.entries.get(i))
                        .map(|e| e.path.clone());
                }
                self.request_listing(tab, pane);
            }
        }
    }

    fn navigate(&mut self, tab: usize, pane: usize, path: PathBuf) {
        // No filesystem access here: the listing worker validates the path and
        // reports an error. This keeps the UI thread free on slow/offline paths.
        // Any navigation abandons a pending rename and hides the address field.
        if self.rename_target.take().is_some() {
            self.address_override = None;
            self.sync_address();
        }
        self.edit_visible = false;
        let prefs = self.folder_prefs.get(&path).copied();
        let p = &mut self.tabs[tab].panes[pane];
        if p.path == path && !p.home {
            return;
        }
        p.home = false;
        p.history.truncate(p.hist_pos + 1);
        p.history.push(path.clone());
        p.hist_pos = p.history.len() - 1;
        p.path = path;
        if let Some(prefs) = prefs {
            p.prefs = prefs;
        }
        self.load_pane(tab, pane);
        if tab == self.active_tab && pane == self.tab().active {
            self.sync_address();
            self.sync_filter();
            self.request_preview();
        }
        self.relayout(self.client.w(), self.client.h());
    }

    /// Switches a pane to the home page (no filesystem access).
    fn go_home(&mut self, tab: usize, pane: usize) {
        self.edit_visible = false;
        if self.rename_target.take().is_some() {
            self.address_override = None;
            self.sync_address();
        }
        let p = &mut self.tabs[tab].panes[pane];
        if p.home {
            return;
        }
        p.home = true;
        p.path = PathBuf::new();
        p.history.truncate(p.hist_pos + 1);
        p.history.push(PathBuf::new());
        p.hist_pos = p.history.len() - 1;
        p.entries.clear();
        p.raw.clear();
        p.groups.clear();
        p.sel = Selection::default();
        p.loading = false;
        if tab == self.active_tab && pane == self.tab().active {
            self.sync_address();
            self.sync_filter();
            self.preview_text.clear();
            self.preview_path = None;
        }
        refresh_home_data(self);
        self.relayout(self.client.w(), self.client.h());
    }

    fn go_up(&mut self) {
        let tab = self.active_tab;
        let pane = self.tab().active;
        if let Some(p) = self.tabs[tab].panes[pane].path.parent() {
            let p = p.to_path_buf();
            self.navigate(tab, pane, p);
        }
    }

    fn go_history(&mut self, back: bool) {
        let tab = self.active_tab;
        let pane = self.tab().active;
        let p = &mut self.tabs[tab].panes[pane];
        let pos = if back {
            p.hist_pos.checked_sub(1)
        } else if p.hist_pos + 1 < p.history.len() {
            Some(p.hist_pos + 1)
        } else {
            None
        };
        let Some(pos) = pos else { return };
        p.hist_pos = pos;
        let path = p.history[pos].clone();
        p.path = path;
        self.load_pane(tab, pane);
        self.sync_address();
        self.relayout(self.client.w(), self.client.h());
    }

    fn sync_address(&mut self) {
        self.pending_address = true;
    }

    fn address_go(&mut self) {
        // See update_filter: WM_GETTEXT is handled by the edit control's own
        // proc and cannot re-enter the App lock.
        let mut buf = [0u16; 1024];
        let n = unsafe { GetWindowTextW(self.edit, buf.as_mut_ptr(), buf.len() as i32) };
        let text = String::from_utf16_lossy(&buf[..n.max(0) as usize])
            .trim()
            .to_string();
        if let Some(old) = self.rename_target.take() {
            if !text.is_empty() && !text.contains('\\') && !text.contains('/') {
                let new_path = old
                    .parent()
                    .map(|p| p.join(&text))
                    .unwrap_or_else(|| PathBuf::from(&text));
                if new_path != old {
                    self.pending = Some(PendingOp::Rename(old, new_path));
                }
            }
            self.sync_address();
            self.reload_all();
            self.pending_focus_main = true;
            self.edit_visible = false;
            self.relayout(self.client.w(), self.client.h());
            return;
        }
        let tab = self.active_tab;
        let pane = self.tab().active;
        self.edit_visible = false;
        if text.is_empty() {
            self.go_home(tab, pane);
            self.pending_focus_main = true;
            self.relayout(self.client.w(), self.client.h());
            return;
        }
        let path = PathBuf::from(text);
        self.navigate(tab, pane, path);
        self.pending_focus_main = true;
        self.relayout(self.client.w(), self.client.h());
    }

    fn new_tab(&mut self) {
        let path = self.active_pane().path.clone();
        let other = path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| path.clone());
        self.tabs.push(Tab {
            panes: [Pane::new(path), Pane::new(other)],
            active: 0,
            dual: false,
        });
        self.active_tab = self.tabs.len() - 1;
        self.load_pane(self.active_tab, 0);
        self.load_pane(self.active_tab, 1);
        self.sync_address();
        self.relayout(self.client.w(), self.client.h());
    }

    fn open_tab(&mut self, path: PathBuf) {
        let other = path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| path.clone());
        self.tabs.push(Tab {
            panes: [Pane::new(path), Pane::new(other)],
            active: 0,
            dual: false,
        });
        self.active_tab = self.tabs.len() - 1;
        self.load_pane(self.active_tab, 0);
        self.load_pane(self.active_tab, 1);
        self.sync_address();
        self.sync_filter();
        self.request_preview();
        self.relayout(self.client.w(), self.client.h());
    }

    fn prepare_context(&mut self, x: i32, y: i32) {
        let hit = self
            .hits
            .iter()
            .rev()
            .find(|h| h.rect.contains(x, y))
            .map(|h| h.action.clone());
        if let Some(Action::Row(p, i)) | Some(Action::TreeCell(p, i)) = hit {
            if p < self.tab().panes.len() && i < self.tabs[self.active_tab].panes[p].entries.len() {
                self.tabs[self.active_tab].active = p;
                self.tabs[self.active_tab].panes[p].sel.single(i);
                self.request_preview();
            }
        }
    }

    fn menu_context(&self) -> MenuCtx {
        let e = self.selected_entry();
        let pane = self.active_pane();
        let favorite = e.as_ref().filter(|x| x.is_dir).and_then(|x| {
            if default_bookmarks().contains(&x.path) {
                None
            } else {
                Some(self.bookmarks.contains(&x.path))
            }
        });
        MenuCtx {
            has_sel: e.is_some(),
            sel_is_dir: e.as_ref().is_some_and(|x| x.is_dir),
            can_paste: self.clipboard.is_some(),
            on_home: pane.home,
            shift: unsafe { GetKeyState(VK_SHIFT as i32) } < 0,
            favorite,
            selected: self.selected_paths(),
            prefs: pane.prefs,
        }
    }

    fn apply_menu(&mut self, cmd: usize) {
        match cmd {
            M_OPEN => {
                if let Some(e) = self.selected_entry() {
                    if e.is_dir {
                        let tab = self.active_tab;
                        let pane = self.tab().active;
                        self.navigate(tab, pane, e.path);
                    } else {
                        self.pending = Some(PendingOp::Open(e.path));
                    }
                }
            }
            M_OPEN_TAB => {
                if let Some(e) = self.selected_entry() {
                    if e.is_dir {
                        self.open_tab(e.path);
                    }
                }
            }
            M_COPY => self.clipboard_copy(false),
            M_CUT => self.clipboard_copy(true),
            M_PASTE => self.clipboard_paste(),
            M_RENAME => self.rename_selected(),
            M_DELETE => self.delete_selected(),
            M_DELETE_FOREVER => self.delete_selection(true),
            M_NEW => self.new_folder(),
            M_REFRESH => {
                let (tab, pane) = (self.active_tab, self.tab().active);
                self.load_pane(tab, pane);
            }
            M_OPEN_WITH => {
                if let Some(e) = self.selected_entry() {
                    self.pending = Some(PendingOp::OpenWith(e.path));
                }
            }
            M_FAVORITE => {
                if let Some(e) = self.selected_entry() {
                    match self.bookmarks.iter().position(|b| *b == e.path) {
                        Some(i) => {
                            self.bookmarks.remove(i);
                        }
                        None => self.bookmarks.push(e.path),
                    }
                }
            }
            M_COPY_PATH => self.copy_path(),
            M_SHOW_IN_WINDOWS => {
                let target = self
                    .selected_entry()
                    .map(|e| e.path)
                    .unwrap_or_else(|| self.active_pane().path.clone());
                if !target.as_os_str().is_empty() {
                    self.pending = Some(PendingOp::ShowInWindows(target));
                }
            }
            M_PROPERTIES => {
                let folder = self.active_pane().path.clone();
                if !folder.as_os_str().is_empty() {
                    self.pending = Some(PendingOp::Properties(folder, self.selected_paths()));
                }
            }
            M_SORT_NAME => self.set_view(|p| p.sort = SortKey::Name),
            M_SORT_DATE => self.set_view(|p| p.sort = SortKey::Date),
            M_SORT_TYPE => self.set_view(|p| p.sort = SortKey::Type),
            M_SORT_SIZE => self.set_view(|p| p.sort = SortKey::Size),
            M_SORT_ASC => self.set_view(|p| p.asc = true),
            M_SORT_DESC => self.set_view(|p| p.asc = false),
            M_GROUP => self.cycle_group(),
            M_VIEW_DETAILS => self.set_view(|p| p.view = ViewMode::Details),
            M_VIEW_ICONS => self.set_view(|p| p.view = ViewMode::Icons),
            M_VIEW_TREEMAP => self.set_view(|p| p.view = ViewMode::Treemap),
            _ => {}
        }
    }

    fn set_view(&mut self, change: impl FnOnce(&mut ViewPrefs)) {
        let (tab, pane) = (self.active_tab, self.tab().active);
        change(&mut self.tabs[tab].panes[pane].prefs);
        self.apply_view(tab, pane);
        self.remember_prefs();
        self.relayout(self.client.w(), self.client.h());
    }

    fn copy_path(&mut self) {
        let mut paths = self.selected_paths();
        if paths.is_empty() && !self.active_pane().home {
            paths.push(self.active_pane().path.clone());
        }
        if !paths.is_empty() {
            self.pending = Some(PendingOp::CopyPath(paths));
        }
    }

    fn shell_menu_op(&self, at: POINT, extended: bool) -> PendingOp {
        PendingOp::ShellMenu {
            folder: self.active_pane().path.clone(),
            paths: self.selected_paths(),
            at,
            extended,
        }
    }

    /// Scrolls the details list so the focused row is visible, counting the
    /// group headers above it.
    fn scroll_to_focus(&mut self) {
        let index = self.tab().active;
        let rows = self.visible_rows(index);
        let pane = self.active_pane();
        let Some(f) = pane.sel.focused() else { return };
        let at = if pane.prefs.view == ViewMode::Details {
            self.display_rows(pane)
                .iter()
                .position(|r| matches!(r, Row::Entry(i) if *i == f))
                .unwrap_or(f)
        } else {
            f
        };
        let p = self.active_pane_mut();
        if at < p.scroll {
            p.scroll = at;
        } else if at >= p.scroll + rows {
            p.scroll = at + 1 - rows;
        }
    }

    fn close_tab(&mut self) {
        if self.tabs.len() <= 1 {
            return;
        }
        self.tabs.remove(self.active_tab);
        self.active_tab = self.active_tab.min(self.tabs.len() - 1);
        self.sync_address();
        self.relayout(self.client.w(), self.client.h());
    }

    fn clipboard_copy(&mut self, cut: bool) {
        let paths = self.selected_paths();
        if paths.is_empty() {
            return;
        }
        self.clipboard = Some((paths, cut));
        self.status = if cut {
            "Cut to clipboard".to_string()
        } else {
            "Copied to clipboard".to_string()
        };
    }

    fn clipboard_paste(&mut self) {
        let Some((paths, cut)) = self.clipboard.clone() else {
            return;
        };
        let dest = self.active_pane().path.clone();
        self.pending = Some(if cut {
            PendingOp::Move(paths, dest)
        } else {
            PendingOp::Copy(paths, dest)
        });
    }

    fn cycle_group(&mut self) {
        let (tab, pane) = (self.active_tab, self.tab().active);
        let p = &mut self.tabs[tab].panes[pane];
        p.prefs.group = !p.prefs.group;
        self.apply_view(tab, pane);
        self.remember_prefs();
        self.relayout(self.client.w(), self.client.h());
    }

    fn cycle_sort(&mut self) {
        let (tab, pane) = (self.active_tab, self.tab().active);
        let p = &mut self.tabs[tab].panes[pane];
        p.prefs.sort = match p.prefs.sort {
            SortKey::Name => SortKey::Size,
            SortKey::Size => SortKey::Date,
            SortKey::Date => SortKey::Type,
            SortKey::Type => SortKey::Name,
        };
        self.apply_view(tab, pane);
        self.remember_prefs();
        self.relayout(self.client.w(), self.client.h());
    }

    fn cycle_view(&mut self) {
        let p = self.active_pane_mut();
        p.prefs.view = match p.prefs.view {
            ViewMode::Details => ViewMode::Icons,
            ViewMode::Icons => ViewMode::Treemap,
            ViewMode::Treemap => ViewMode::Details,
        };
        self.remember_prefs();
        self.relayout(self.client.w(), self.client.h());
    }

    fn toggle_storage(&mut self) {
        let p = self.active_pane_mut();
        p.prefs.view = if p.prefs.view == ViewMode::Treemap {
            ViewMode::Details
        } else {
            ViewMode::Treemap
        };
        self.remember_prefs();
        self.relayout(self.client.w(), self.client.h());
    }

    fn rename_selected(&mut self) {
        let Some(e) = self.selected_entry() else {
            return;
        };
        self.rename_target = Some(e.path.clone());
        let name = e
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.address_override = Some(name);
        self.edit_visible = true;
        self.pending_address = true;
        self.pending_focus_edit = true;
        self.relayout(self.client.w(), self.client.h());
        self.status = "Rename: edit the address field and press Go".to_string();
    }

    fn new_folder(&mut self) {
        let dir = self.active_pane().path.clone();
        self.pending = Some(PendingOp::NewFolder(dir));
    }

    fn selected_paths(&self) -> Vec<PathBuf> {
        let p = self.active_pane();
        let indices = if p.sel.count() > 0 {
            p.sel.indices()
        } else {
            p.sel.focused().into_iter().collect()
        };
        indices
            .into_iter()
            .filter_map(|i| p.entries.get(i))
            .map(|e| e.path.clone())
            .collect()
    }

    /// The Delete key, button and menu entry: the Recycle Bin, or with Shift
    /// held a permanent delete, as in Windows.
    fn delete_selected(&mut self) {
        let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
        self.delete_selection(shift);
    }

    /// Queues the delete. The confirmation and shell call run in the message
    /// loop, outside the App lock (they pump messages).
    fn delete_selection(&mut self, permanent: bool) {
        let paths = self.selected_paths();
        if paths.is_empty() {
            return;
        }
        self.pending = Some(delete_op(paths, permanent));
    }

    fn transfer(&mut self, copy: bool) {
        let paths = self.selected_paths();
        if paths.is_empty() {
            return;
        }
        let dest = self.other_pane_path();
        self.pending = Some(if copy {
            PendingOp::Copy(paths, dest)
        } else {
            PendingOp::Move(paths, dest)
        });
    }

    fn selected_entry(&self) -> Option<Entry> {
        let p = self.active_pane();
        p.sel.focused().and_then(|i| p.entries.get(i)).cloned()
    }

    fn other_pane_path(&self) -> PathBuf {
        let t = self.tab();
        t.panes[1 - t.active].path.clone()
    }

    fn key(&mut self, vk: usize) {
        let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
        let alt = unsafe {
            GetKeyState(0x12 /* VK_MENU */ as i32)
        } < 0;
        if ctrl {
            match vk {
                0x54 => return self.new_tab(),   // T
                0x57 => return self.close_tab(), // W
                0x41 => {
                    // A: select all
                    let p = self.active_pane_mut();
                    let len = p.entries.len();
                    p.sel.select_all(len);
                    self.request_preview();
                }
                0x4C => {
                    // L: show and focus the address field (applied after the lock)
                    self.edit_visible = true;
                    self.pending_focus_edit = true;
                    self.sync_address();
                    self.relayout(self.client.w(), self.client.h());
                }
                0x46 => {
                    // F: focus the filter
                    self.pending_focus_filter = true;
                }
                0x47 => {
                    self.cycle_group();
                    return;
                }
                0x5A => {
                    // Z: undo the last journaled operation (executed outside
                    // the App lock by run_pending). Refused while a transfer
                    // is running so the inverse cannot race the worker.
                    if self.op_cancel.is_none() && self.pending.is_none() {
                        self.pending = Some(PendingOp::Undo);
                    }
                    return;
                }
                0x43 => {
                    if unsafe { GetKeyState(VK_SHIFT as i32) } < 0 {
                        self.copy_path();
                        return;
                    }
                    self.clipboard_copy(false);
                    unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
                    return;
                }
                0x58 => {
                    self.clipboard_copy(true);
                    unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
                    return;
                }
                0x56 => {
                    self.clipboard_paste();
                    return;
                }
                _ => {}
            }
        }
        if alt && vk == VK_LEFT {
            return self.go_history(true);
        }
        if alt && vk == VK_RIGHT {
            return self.go_history(false);
        }
        match vk {
            VK_TAB => {
                if self.tab().dual {
                    let t = self.tab_mut();
                    t.active = 1 - t.active;
                } else {
                    self.tab_mut().active = 0;
                }
                self.sync_address();
                self.sync_filter();
                self.request_preview();
            }
            VK_BACK => self.go_up(),
            VK_F2 => self.rename_selected(),
            VK_F3 => self.preview = !self.preview,
            VK_F4 => {
                let p = self.active_pane_mut();
                p.prefs.view = if p.prefs.view == ViewMode::Details {
                    ViewMode::Treemap
                } else {
                    ViewMode::Details
                };
            }
            VK_F5 => self.transfer(true),
            VK_F6 => self.transfer(false),
            VK_F7 => self.new_folder(),
            VK_DELETE => self.delete_selected(),
            VK_UP | VK_DOWN => {
                let delta = if vk == VK_UP { -1 } else { 1 };
                let extend = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
                let p = self.active_pane_mut();
                let len = p.entries.len();
                p.sel.move_by(delta, extend, len);
                self.scroll_to_focus();
                self.request_preview();
            }
            VK_RETURN => self.apply_menu(M_OPEN),
            VK_ESCAPE => {
                self.drag = None;
                if self.edit_visible {
                    self.edit_visible = false;
                    self.address_override = None;
                    self.sync_address();
                    self.relayout(self.client.w(), self.client.h());
                }
                if let Some(token) = &self.op_cancel {
                    token.cancel();
                    self.status = "Cancelling - please wait".to_string();
                }
                if self.rename_target.take().is_some() {
                    self.address_override = None;
                    self.sync_address();
                }
                self.pending_focus_main = true;
            }
            _ => return,
        }
        self.relayout(self.client.w(), self.client.h());
    }

    fn wheel(&mut self, delta: i32, x: i32, y: i32) {
        let pane = if self.tab().dual {
            if self.pane_rect(0).contains(x, y) {
                0
            } else if self.pane_rect(1).contains(x, y) {
                1
            } else {
                self.tab().active
            }
        } else {
            0
        };
        let p = &mut self.tab_mut().panes[pane];
        if delta < 0 {
            p.scroll = p.scroll.saturating_add(3);
        } else {
            p.scroll = p.scroll.saturating_sub(3);
        }
    }

    fn pane_rect(&self, pane: usize) -> RECT {
        pane_rects(self.client, self.tab().dual, self.preview)[pane.min(1)]
    }

    fn mouse_move(&mut self, x: i32, y: i32, buttons: bool) {
        if buttons {
            if let Some(d) = self.drag.as_mut() {
                let dx = x - d.start.x;
                let dy = y - d.start.y;
                if !d.active && dx * dx + dy * dy > 25 {
                    d.active = true;
                }
            }
            if self.drag.as_ref().is_some_and(|d| d.active) {
                let target = self.drop_target_at(x, y);
                let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
                if let Some(d) = self.drag.as_mut() {
                    d.target = target;
                    d.move_hint = shift;
                }
                unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
            }
        }
        let hover = self
            .buttons
            .iter()
            .chain(self.tab_hits.iter())
            .find(|b| b.rect.contains(x, y))
            .map(|b| b.action.clone())
            .or_else(|| {
                self.hits
                    .iter()
                    .rev()
                    .find(|h| h.rect.contains(x, y))
                    .map(|h| h.action.clone())
            });
        if hover != self.hover_action {
            self.hover_action = hover;
            unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
        }
    }

    fn drop_target_at(&self, x: i32, y: i32) -> Option<PathBuf> {
        if let Some(h) = self.hits.iter().rev().find(|h| h.rect.contains(x, y)) {
            if let Action::Row(p, i) | Action::TreeCell(p, i) = &h.action {
                if let Some(e) = self
                    .tabs
                    .get(self.active_tab)
                    .and_then(|t| t.panes.get(*p))
                    .and_then(|p| p.entries.get(*i))
                {
                    if e.is_dir {
                        return Some(e.path.clone());
                    }
                }
            }
        }
        let panes = if self.tab().dual { 2 } else { 1 };
        for p in 0..panes {
            if self.pane_rect(p).contains(x, y) {
                return Some(self.tabs[self.active_tab].panes[p].path.clone());
            }
        }
        None
    }

    fn finish_drag(&mut self) {
        let Some(d) = self.drag.take() else { return };
        if !d.active {
            return;
        }
        let Some(target) = d.target else { return };
        for p in &d.paths {
            if target == *p || target.starts_with(p) {
                self.status = "Cannot drop a folder into itself".to_string();
                return;
            }
        }
        self.pending = Some(if d.move_hint {
            PendingOp::Move(d.paths, target)
        } else {
            PendingOp::Copy(d.paths, target)
        });
    }

    fn click(&mut self, x: i32, y: i32, double: bool) {
        let action = self
            .buttons
            .iter()
            .chain(self.tab_hits.iter())
            .find(|b| b.rect.contains(x, y))
            .map(|b| b.action.clone())
            .or_else(|| {
                self.hits
                    .iter()
                    .find(|h| h.rect.contains(x, y))
                    .map(|h| h.action.clone())
            });
        let Some(action) = action else { return };
        if !matches!(action, Action::Row(_, _) | Action::TreeCell(_, _)) {
            self.drag = None;
        }
        match action {
            Action::Tab(i) => {
                if i < self.tabs.len() {
                    self.active_tab = i;
                    self.sync_address();
                    self.sync_filter();
                    self.request_preview();
                    self.relayout(self.client.w(), self.client.h());
                }
            }
            Action::CloseTab(i) => {
                if i < self.tabs.len() {
                    self.active_tab = i;
                    self.close_tab();
                    self.sync_filter();
                    self.request_preview();
                }
            }
            Action::NewTab => self.new_tab(),
            Action::Back => self.go_history(true),
            Action::Forward => self.go_history(false),
            Action::Up => self.go_up(),
            Action::Go => self.address_go(),
            Action::Refresh => {
                let (tab, pane) = (self.active_tab, self.tab().active);
                self.load_pane(tab, pane);
            }
            Action::Cut => self.clipboard_copy(true),
            Action::Paste => self.clipboard_paste(),
            Action::Rename => self.rename_selected(),
            Action::SortCycle => self.cycle_sort(),
            Action::Storage => self.toggle_storage(),
            Action::More => self.pending = Some(PendingOp::Help),
            Action::ToggleView => self.cycle_view(),
            Action::ToggleDual => {
                let t = self.tab_mut();
                t.dual = !t.dual;
                if !t.dual && t.active == 1 {
                    // Keep the pane the user was using visible.
                    t.panes.swap(0, 1);
                    t.active = 0;
                }
                self.sync_address();
                self.sync_filter();
                self.request_preview();
                self.relayout(self.client.w(), self.client.h());
            }
            Action::TogglePreview => {
                self.preview = !self.preview;
                self.relayout(self.client.w(), self.client.h());
            }
            Action::ToggleTheme => {
                self.dark = !self.dark;
                set_title_bar(self.hwnd, self.dark);
                self.relayout(self.client.w(), self.client.h());
            }
            Action::Sort(pane, key) => {
                let tab = self.active_tab;
                let p = &mut self.tabs[tab].panes[pane];
                if p.prefs.sort == key {
                    p.prefs.asc = !p.prefs.asc;
                } else {
                    p.prefs.sort = key;
                    p.prefs.asc = true;
                }
                self.apply_view(tab, pane);
                self.remember_prefs();
                self.relayout(self.client.w(), self.client.h());
            }
            Action::NewFolder => self.new_folder(),
            Action::Delete => self.delete_selected(),
            Action::Copy => self.clipboard_copy(false),
            Action::Crumb(p, path) => {
                if p >= self.tab().panes.len() || (p == 1 && !self.tab().dual) {
                    return;
                }
                self.tabs[self.active_tab].active = p;
                self.navigate(self.active_tab, p, path);
            }
            Action::Home => {
                let tab = self.active_tab;
                let pane = self.tab().active;
                self.go_home(tab, pane);
            }
            Action::OpenPath(path) => {
                let tab = self.active_tab;
                let pane = self.tab().active;
                self.navigate(tab, pane, path);
            }
            Action::EditPath => {
                self.edit_visible = true;
                self.pending_focus_edit = true;
                self.sync_address();
                self.relayout(self.client.w(), self.client.h());
            }
            Action::CycleAccent => {
                self.accent = (self.accent + 1) % palette::Accent::ALL.len();
                self.accent_dirty = true;
                self.relayout(self.client.w(), self.client.h());
            }
            Action::TogglePin(i) => {
                if i < self.pins.enabled.len() {
                    self.pins.enabled[i] = !self.pins.enabled[i];
                    self.pins_dirty = true;
                    refresh_home_data(self);
                    self.relayout(self.client.w(), self.client.h());
                }
            }
            Action::RestorePins => {
                self.pins.enabled = [true; 6];
                self.pins_dirty = true;
                refresh_home_data(self);
                self.relayout(self.client.w(), self.client.h());
            }
            Action::OpenFile(path) => {
                // Recent queuing happens in run_pending outside the App lock;
                // doing it here would re-lock the mutex this handler runs
                // under (review must-fix: deterministic UI deadlock).
                self.pending = Some(PendingOp::Open(path));
            }
            Action::ToggleRecent => {
                self.recent_toggle = Some(!self.recent_on);
            }
            Action::Bookmark(i) => {
                if let Some(path) = self.bookmarks.get(i).cloned() {
                    let tab = self.active_tab;
                    let pane = self.tab().active;
                    self.navigate(tab, pane, path);
                }
            }
            Action::RecycleBin => self.pending = Some(PendingOp::RecycleBin),
            Action::AddBookmark => {
                let p = self.active_pane().path.clone();
                if !p.as_os_str().is_empty() && !self.bookmarks.contains(&p) {
                    self.bookmarks.push(p);
                }
            }
            Action::Row(p, i) => {
                if p >= self.tab().panes.len()
                    || (p == 1 && !self.tab().dual)
                    || i >= self.tabs[self.active_tab].panes[p].entries.len()
                {
                    return;
                }
                self.tab_mut().active = p;
                let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
                let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
                let len = self.tabs[self.active_tab].panes[p].entries.len();
                self.tabs[self.active_tab].panes[p]
                    .sel
                    .click(i, ctrl, shift, len);
                let target = self.tabs[self.active_tab].panes[p].entries.get(i).cloned();
                if double {
                    self.drag = None;
                    if let Some(e) = target {
                        if e.is_dir {
                            self.navigate(self.active_tab, p, e.path);
                        } else {
                            self.pending = Some(PendingOp::Open(e.path));
                        }
                    }
                } else {
                    let paths = self.selected_paths();
                    self.drag = Some(DragState {
                        paths,
                        start: POINT { x, y },
                        active: false,
                        target: None,
                        move_hint: false,
                    });
                }
                self.sync_address();
                self.request_preview();
                unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
            }
            Action::Group(p, group) => {
                if p >= self.tab().panes.len() || (p == 1 && !self.tab().dual) {
                    return;
                }
                self.tab_mut().active = p;
                if !self.collapsed.remove(&group) {
                    self.collapsed.insert(group);
                }
                unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
            }
            Action::ScrollPage(p, dir) => {
                if p < self.tab().panes.len() {
                    let step = 10i32 * dir;
                    let cur = self.tabs[self.active_tab].panes[p].scroll as i32;
                    self.tabs[self.active_tab].panes[p].scroll = (cur + step).max(0) as usize;
                    unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
                }
            }
            Action::TreeCell(p, i) => {
                if p >= self.tab().panes.len()
                    || (p == 1 && !self.tab().dual)
                    || i >= self.tabs[self.active_tab].panes[p].entries.len()
                {
                    return;
                }
                self.tab_mut().active = p;
                let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
                let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
                let len = self.tabs[self.active_tab].panes[p].entries.len();
                self.tabs[self.active_tab].panes[p]
                    .sel
                    .click(i, ctrl, shift, len);
                let target = self.tabs[self.active_tab].panes[p].entries.get(i).cloned();
                if double {
                    self.drag = None;
                    if let Some(e) = target {
                        if e.is_dir {
                            self.navigate(self.active_tab, p, e.path);
                        } else {
                            self.pending = Some(PendingOp::Open(e.path));
                        }
                    }
                } else {
                    let paths = self.selected_paths();
                    self.drag = Some(DragState {
                        paths,
                        start: POINT { x, y },
                        active: false,
                        target: None,
                        move_hint: false,
                    });
                }
                self.sync_address();
                self.request_preview();
                unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
            }
        }
    }
}

/// Headless render helper: requests the visible entries' shell icons and
/// waits (bounded) for the cache to fill so screenshots show real icons.
fn prefetch_icons(app: &App) {
    if std::env::var_os("LYFE_NO_PREFETCH").is_some() {
        return;
    }
    let pane = app.active_pane();
    if pane.home {
        return;
    }
    let large = pane.prefs.view == ViewMode::Icons;
    let mut keys = Vec::new();
    for e in pane.entries.iter().take(200) {
        let k = icon_key(e);
        if app.icons.get(&k, large).is_none() {
            app.icons.request(&k, large);
            keys.push(k);
        }
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(4000);
    while std::time::Instant::now() < deadline {
        app.icons.drain();
        if keys.iter().all(|k| app.icons.get(k, large).is_some()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
}

/// A menu to draw over a headless render.
struct Overlay {
    /// "file", "folder" or "background".
    kind: String,
    /// Index drawn as focused.
    hot: Option<usize>,
    /// Submenu row to open, by label.
    submenu: Option<String>,
    shift: bool,
}

fn draw_menu_overlay(app: &mut App, g: &mut Gdi, o: &Overlay) {
    let want_dir = o.kind == "folder";
    if o.kind == "background" {
        app.active_pane_mut().sel.clear();
    } else if let Some(i) = app
        .active_pane()
        .entries
        .iter()
        .position(|e| e.is_dir == want_dir)
    {
        app.active_pane_mut().sel.single(i);
        app.scroll_to_focus();
    }
    app.draw(g, &mut Vec::new());
    let mut ctx = app.menu_context();
    ctx.shift = o.shift;
    let model = context_model(&ctx);
    let dpi = DPI.load(Ordering::Relaxed);
    let fonts = menu::Fonts::new(dpi);
    let theme = app.theme();
    let row = fonts.row;
    let l = menu::layout(&model, dpi, &mut |s| g.text_width(s, row));
    let at = POINT {
        x: sidebar_w() + dscale(150),
        y: tab_h() + bar_h() + dscale(60),
    };
    let at = menu::place(app.client, at, l.width, l.height, at.x);
    let open = o.submenu.as_ref().and_then(|name| {
        (0..model.len()).find(|&i| model.get(i).is_some_and(|x| &x.label == name))
    });
    let (hot, keyboard) = match open {
        Some(i) => (Some(i), false),
        None => (o.hot, o.hot.is_some()),
    };
    menu::paint(g, &theme, &fonts, &model, &l, at, dpi, hot, keyboard);
    if let Some(i) = open {
        let child = menu::Model {
            actions: Vec::new(),
            items: model.get(i).map(|x| x.submenu.clone()).unwrap_or_default(),
        };
        let cl = menu::layout(&child, dpi, &mut |s| g.text_width(s, row));
        let p = menu::place(
            app.client,
            POINT {
                x: at.x + l.width - dscale(4),
                y: at.y + l.rects[i].top - dscale(5),
            },
            cl.width,
            cl.height,
            at.x + dscale(4),
        );
        menu::paint(
            g,
            &theme,
            &fonts,
            &child,
            &cl,
            p,
            dpi,
            o.hot,
            o.hot.is_some(),
        );
    }
}

fn render_to_bmp(
    app: &mut App,
    path: &Path,
    w: i32,
    h: i32,
    overlay: Option<&Overlay>,
) -> std::io::Result<()> {
    unsafe {
        let screen = GetDC(0);
        let mem = CreateCompatibleDC(screen);
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(screen, &bmi, 0, &mut bits, 0, 0);
        if dib == 0 || bits.is_null() {
            return Err(std::io::Error::other("CreateDIBSection failed"));
        }
        let old = SelectObject(mem, dib);
        {
            let mut g = Gdi::new(mem);
            let mut hits = Vec::new();
            app.draw(&mut g, &mut hits);
            app.hits = hits;
            if let Some(o) = overlay {
                draw_menu_overlay(app, &mut g, o);
            }
        }
        let pixels = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
        write_bmp(path, w, h, pixels)?;
        SelectObject(mem, old);
        DeleteObject(dib);
        DeleteDC(mem);
        ReleaseDC(0, screen);
    }
    Ok(())
}

fn write_bmp(path: &Path, w: i32, h: i32, bgra: &[u8]) -> std::io::Result<()> {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    let pixel_bytes = (w * h * 4) as u32;
    let file_size = 14 + 40 + pixel_bytes;
    f.write_all(b"BM")?;
    f.write_all(&file_size.to_le_bytes())?;
    f.write_all(&[0u8; 4])?;
    f.write_all(&54u32.to_le_bytes())?;
    f.write_all(&40u32.to_le_bytes())?;
    f.write_all(&w.to_le_bytes())?;
    f.write_all(&(-h).to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?;
    f.write_all(&32u16.to_le_bytes())?;
    f.write_all(&0u32.to_le_bytes())?;
    f.write_all(&pixel_bytes.to_le_bytes())?;
    f.write_all(&[0u8; 16])?;
    let mut row = vec![0u8; (w * 4) as usize];
    for y in 0..h {
        let src = &bgra[(y * w * 4) as usize..((y + 1) * w * 4) as usize];
        row.copy_from_slice(src);
        for x in 0..w as usize {
            row[x * 4 + 3] = 255;
        }
        f.write_all(&row)?;
    }
    f.flush()
}

/// Opens the right-click menu at `at` (screen coordinates) and runs the
/// choice. Never call it under the App lock: the menu runs its own loop.
fn open_context_menu(hwnd: HWND, at: POINT, keyboard: bool) {
    let Some(app) = APP.get() else { return };
    let (ctx, theme) = {
        let a = app.lock().unwrap();
        (a.menu_context(), a.theme())
    };
    let dpi = DPI.load(Ordering::Relaxed);
    let cmd = menu::show(hwnd, context_model(&ctx), at, theme, dpi, keyboard);
    if cmd != 0 {
        {
            let mut a = app.lock().unwrap();
            // A listing that changed while the menu was open must not turn
            // the command onto other files.
            if a.selected_paths() != ctx.selected {
                a.status = "The selection changed: nothing was done".to_string();
            } else if cmd == M_MORE {
                a.pending = Some(a.shell_menu_op(at, ctx.shift));
            } else {
                a.apply_menu(cmd);
            }
        }
        run_pending(hwnd);
    }
    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
}

/// The menu key or Shift+F10: open the menu at the focused row.
fn open_context_menu_from_keyboard(hwnd: HWND) {
    let Some(app) = APP.get() else { return };
    let mut at = {
        let a = app.lock().unwrap();
        let pane = a.tab().active;
        let row = a.active_pane().sel.focused().and_then(|i| {
            a.hits
                .iter()
                .find(|h| h.action == Action::Row(pane, i) || h.action == Action::TreeCell(pane, i))
        });
        match row {
            Some(h) => POINT {
                x: h.rect.left + dscale(60),
                y: h.rect.bottom,
            },
            None => {
                let r = a.pane_rect(pane);
                POINT {
                    x: r.left + dscale(40),
                    y: r.top + dscale(40),
                }
            }
        }
    };
    unsafe { ClientToScreen(hwnd, &mut at) };
    open_context_menu(hwnd, at, true);
}

fn show_help(hwnd: HWND) {
    let text = wide(
        "Explorer shortcuts\n\n\
         Ctrl+T / Ctrl+W   new / close tab\n\
         Ctrl+L / Ctrl+F   address / search\n\
         Ctrl+A            select all\n\
         Ctrl+C / X / V    copy / cut / paste\n\
         Ctrl+G            group by date\n\
         Tab               switch pane\n\
         Alt+Left/Right    back / forward\n\
         Backspace         up one folder\n\
         F2                rename\n\
         F3 / F4           preview / view mode\n\
         F5 / F6           copy / move to other pane\n\
         F7 / Delete       new folder / Recycle Bin\n\
         Shift+Delete      delete permanently\n\
         Shift+F10         right-click menu\n\
         Alt+Enter         properties\n\
         Ctrl+Shift+C      copy path\n\n\
         Preview, dual pane and treemap are optional toggles.\n\
         Administrator storage mode is not implemented.",
    );
    let caption = wide("Explorer");
    unsafe { MessageBoxW(hwnd, text.as_ptr(), caption.as_ptr(), MB_OK) };
}

fn confirm(hwnd: HWND, op: &PendingOp) -> bool {
    let m = wide(&op.describe());
    let c = wide("Explorer");
    let mut flags = MB_YESNO | MB_ICONWARNING;
    // Enter must not destroy anything for good.
    if matches!(op, PendingOp::DeleteForever(_)) {
        flags |= MB_DEFBUTTON2;
    }
    (unsafe { MessageBoxW(hwnd, m.as_ptr(), c.as_ptr(), flags) }) == IDYES
}

/// What the shell is asked to do: function, sources, destination and flags.
/// `None` for operations that are not the shell's.
fn shell_params(op: &PendingOp) -> Option<(u32, &[PathBuf], Option<&Path>, u16)> {
    Some(match op {
        PendingOp::Help
        | PendingOp::ShellMenu { .. }
        | PendingOp::Properties(..)
        | PendingOp::OpenWith(_)
        | PendingOp::ShowInWindows(_)
        | PendingOp::CopyPath(_)
        | PendingOp::RecycleBin
        | PendingOp::NewFolder(_)
        | PendingOp::Rename(_, _)
        | PendingOp::Open(_)
        | PendingOp::Undo => return None,
        // Without FOF_ALLOWUNDO nothing goes to the Recycle Bin.
        PendingOp::DeleteForever(v) => (FO_DELETE, v.as_slice(), None, FOF_NOCONFIRMATION),
        PendingOp::Delete(v) => (
            FO_DELETE,
            v.as_slice(),
            None,
            FOF_ALLOWUNDO | FOF_WANTNUKEWARNING,
        ),
        PendingOp::Copy(v, d) => (FO_COPY, v.as_slice(), Some(d.as_path()), FOF_ALLOWUNDO),
        PendingOp::Move(v, d) => (FO_MOVE, v.as_slice(), Some(d.as_path()), FOF_ALLOWUNDO),
    })
}

fn shell_op_ui(hwnd: HWND, op: &PendingOp) -> (i32, bool) {
    match shell_params(op) {
        Some((func, paths, to, flags)) => shell_op_raw(hwnd, func, paths, to, flags),
        None => (0, false),
    }
}

/// Reads the dropped paths from an HDROP and frees it. The drop point is in
/// client coordinates.
fn read_hdrop(hdrop: isize) -> (Vec<PathBuf>, POINT) {
    let count = unsafe { DragQueryFileW(hdrop, u32::MAX, std::ptr::null_mut(), 0) };
    let mut paths = Vec::new();
    for i in 0..count {
        let len = unsafe { DragQueryFileW(hdrop, i, std::ptr::null_mut(), 0) };
        let mut buf = vec![0u16; len as usize + 1];
        unsafe { DragQueryFileW(hdrop, i, buf.as_mut_ptr(), buf.len() as u32) };
        paths.push(PathBuf::from(String::from_utf16_lossy(
            &buf[..len as usize],
        )));
    }
    let mut pt = POINT::default();
    unsafe {
        DragQueryPoint(hdrop, &mut pt);
        DragFinish(hdrop);
    }
    (paths, pt)
}

/// The raw shell file-operation call. Kept separate so tests can run it with
/// silent flags on synthetic fixtures.
fn shell_op_raw(
    hwnd: HWND,
    func: u32,
    paths: &[PathBuf],
    to: Option<&Path>,
    flags: u16,
) -> (i32, bool) {
    let mut from_w: Vec<u16> = Vec::new();
    for p in paths {
        from_w.extend(p.as_os_str().encode_wide());
        from_w.push(0);
    }
    from_w.push(0);
    let to_w: Option<Vec<u16>> = to.map(|p| {
        let mut v: Vec<u16> = p.as_os_str().encode_wide().collect();
        v.push(0);
        v.push(0);
        v
    });
    let op_struct = ShFileOpStructW {
        hwnd,
        wFunc: func,
        pFrom: from_w.as_ptr(),
        pTo: to_w
            .as_ref()
            .map(|v| v.as_ptr())
            .unwrap_or(std::ptr::null()),
        fFlags: flags,
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };
    let code = unsafe { SHFileOperationW(&op_struct) };
    (code, op_struct.fAnyOperationsAborted != 0)
}

/// First path component as a volume key ("C:", "\\SERVER\SHARE").
/// Retained as the tested reference for the same-volume check; the async
/// fileops engine now performs moves.
#[allow(dead_code)]
fn volume_key(p: &Path) -> String {
    p.components()
        .next()
        .map(|c| c.as_os_str().to_string_lossy().to_uppercase())
        .unwrap_or_default()
}

/// Moves items by rename when source and destination are on the same volume
/// and the target name is free. Returns (moved, remaining). This is the
/// independently implemented version of the audited RustyFiles principle that
/// a same-volume move is a rename. Retained as the tested reference; the
/// async fileops engine now performs moves.
#[allow(dead_code)]
fn fast_move(paths: &[PathBuf], dest: &Path) -> (usize, Vec<PathBuf>) {
    let dest_key = volume_key(dest);
    let mut moved = 0usize;
    let mut rest = Vec::new();
    for p in paths {
        let Some(name) = p.file_name() else {
            rest.push(p.clone());
            continue;
        };
        let target = dest.join(name);
        if volume_key(p) != dest_key || target.exists() {
            rest.push(p.clone());
            continue;
        }
        match std::fs::rename(p, &target) {
            Ok(()) => moved += 1,
            Err(_) => rest.push(p.clone()),
        }
    }
    (moved, rest)
}

fn set_status_and_reload(hwnd: HWND, status: String) {
    if let Some(app) = APP.get() {
        let mut a = app.lock().unwrap();
        a.status = status;
        a.reload_all();
        unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
    }
}

/// Runs queued modal/shell operations outside the App lock. A re-entrant call
/// (from messages dispatched inside a modal dialog) returns immediately; the
/// outer loop picks up anything queued meanwhile.
/// Appends a completed operation to the in-memory undo queue. Pure in-memory
/// push, safe under the App lock; the disk write happens in flush_journal.
fn queue_journal(record: undo::OpRecord) {
    if let Some(app) = APP.get() {
        let mut a = app.lock().unwrap();
        a.pending_journal.push(record);
    }
}

/// Writes queued undo records to the journal file. Takes the journal out of
/// the App so all filesystem I/O happens outside the lock. Surfaces write
/// failures in the status bar instead of ignoring them.
fn flush_journal() {
    let (mut journal, records) = {
        let Some(app) = APP.get() else { return };
        let mut a = app.lock().unwrap();
        if a.pending_journal.is_empty() {
            return;
        }
        (a.journal.take(), std::mem::take(&mut a.pending_journal))
    };
    let mut failed = false;
    if let Some(j) = journal.as_mut() {
        for r in records {
            if j.push(r).is_err() {
                failed = true;
            }
        }
    }
    if let Some(app) = APP.get() {
        let mut a = app.lock().unwrap();
        if a.journal.is_none() {
            a.journal = journal;
        }
        if failed {
            a.status = "Warning: undo journal write failed".to_string();
        }
    }
}

/// Recomputes home page data on a worker thread (known-folder and drive
/// queries must never run on the UI thread or under the App lock).
fn refresh_home_data(app: &App) {
    if app.home_refreshing.swap(true, Ordering::SeqCst) {
        return;
    }
    let pins = app.pins.clone();
    let shared = std::sync::Arc::clone(&app.shared);
    let hwnd = app.hwnd;
    let flag = std::sync::Arc::clone(&app.home_refreshing);
    std::thread::spawn(move || {
        let cards = home::quick_access(&pins);
        let drives = home::drives();
        flag.store(false, Ordering::SeqCst);
        shared
            .done
            .lock()
            .unwrap()
            .push(Completion::HomeData(cards, drives));
        unsafe {
            PostMessageW(hwnd, WM_APP_ASYNC, 0, 0);
        }
    });
}

/// Queues a file open for the opt-in recent list (in-memory; flushed outside
/// the lock by flush_recent).
fn queue_recent(path: PathBuf) {
    if let Some(app) = APP.get() {
        let mut a = app.lock().unwrap();
        a.pending_recent.push(path);
    }
}

fn flush_recent() {
    let (mut recent, paths) = {
        let Some(app) = APP.get() else { return };
        let mut a = app.lock().unwrap();
        if a.pending_recent.is_empty() {
            return;
        }
        (a.recent.take(), std::mem::take(&mut a.pending_recent))
    };
    let mut items = Vec::new();
    if let Some(r) = recent.as_mut() {
        for p in paths {
            r.record(&p);
        }
        items = r.items();
    }
    if let Some(app) = APP.get() {
        let mut a = app.lock().unwrap();
        if a.recent.is_none() {
            a.recent = recent;
        }
        a.recent_items = items;
    }
}

/// Applies a deferred recent-files opt-in change (file I/O outside the lock).
fn apply_recent_toggle() {
    let (toggle, mut recent) = {
        let Some(app) = APP.get() else { return };
        let mut a = app.lock().unwrap();
        let Some(on) = a.recent_toggle.take() else {
            return;
        };
        (on, a.recent.take())
    };
    let mut items = Vec::new();
    if let Some(r) = recent.as_mut() {
        let _ = r.set_enabled(&state_dir(), toggle);
        items = r.items();
    }
    if let Some(app) = APP.get() {
        let mut a = app.lock().unwrap();
        if a.recent.is_none() {
            a.recent = recent;
        }
        a.recent_on = toggle;
        a.recent_items = items;
    }
}

fn save_pins_if_dirty() {
    let (dirty, pins) = {
        let Some(app) = APP.get() else { return };
        let mut a = app.lock().unwrap();
        if !a.pins_dirty {
            return;
        }
        a.pins_dirty = false;
        (true, a.pins.clone())
    };
    if dirty {
        let _ = pins.save(&state_dir());
    }
}

/// Bounded wait for a background job's done flag. Returns true when the job
/// finished within `max`, false on timeout. Never blocks longer than `max`.
fn wait_for_job(done: &AtomicBool, max: std::time::Duration) -> bool {
    let deadline = std::time::Instant::now() + max;
    while !done.load(Ordering::SeqCst) && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    done.load(Ordering::SeqCst)
}

/// After a command from the Windows menu: keep Explorer's own clipboard in
/// step with Cut and Copy, and show what changed.
fn after_shell_verb(hwnd: HWND, verb: &str, paths: &[PathBuf]) {
    if let Some(app) = APP.get() {
        let mut a = app.lock().unwrap();
        if matches!(verb, "cut" | "copy") && !paths.is_empty() {
            a.clipboard = Some((paths.to_vec(), verb == "cut"));
        }
        a.reload_all();
        unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
    }
}

fn run_pending(hwnd: HWND) {
    if OP_BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    flush_journal();
    save_accent_if_dirty();
    save_pins_if_dirty();
    flush_recent();
    apply_recent_toggle();
    loop {
        let op = {
            let Some(app) = APP.get() else { break };
            let mut a = app.lock().unwrap();
            a.pending.take()
        };
        let Some(op) = op else { break };
        if let PendingOp::Open(path) = &op {
            queue_recent(path.clone());
            let w = wide(&path.to_string_lossy());
            unsafe {
                ShellExecuteW(
                    hwnd,
                    std::ptr::null(),
                    w.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    SW_SHOWNORMAL,
                );
            }
            continue;
        }
        if matches!(op, PendingOp::Help) {
            show_help(hwnd);
            continue;
        }
        // Shell calls pump messages, so they run here, unlocked.
        match &op {
            PendingOp::ShellMenu {
                folder,
                paths,
                at,
                extended,
            } => {
                if let Some(verb) = shell::show_shell_menu(hwnd, folder, paths, *at, *extended) {
                    after_shell_verb(hwnd, &verb, paths);
                }
                continue;
            }
            PendingOp::Properties(folder, paths) => {
                if !shell::invoke_verb(hwnd, folder, paths, "properties") {
                    set_status_and_reload(hwnd, "Properties are not available".to_string());
                }
                continue;
            }
            PendingOp::OpenWith(path) => {
                shell::open_with(hwnd, path);
                continue;
            }
            PendingOp::ShowInWindows(path) => {
                shell::show_in_windows(path);
                continue;
            }
            PendingOp::CopyPath(paths) => {
                let status = if shell::copy_text(hwnd, &shell::path_text(paths)) {
                    "Path copied"
                } else {
                    "The clipboard is in use"
                };
                set_status_and_reload(hwnd, status.to_string());
                continue;
            }
            PendingOp::RecycleBin => {
                shell::open_recycle_bin(hwnd);
                continue;
            }
            _ => {}
        }
        if matches!(op, PendingOp::Undo) {
            // Flush queued records, then perform the inverse operation.
            // All filesystem I/O happens here, outside the App lock.
            flush_journal();
            let mut journal = {
                let Some(app) = APP.get() else { break };
                let mut a = app.lock().unwrap();
                a.journal.take()
            };
            let status = match journal.as_mut() {
                Some(j) => match j.undo_last() {
                    Ok(msg) => msg,
                    Err(e) => e,
                },
                None => "Undo journal unavailable".to_string(),
            };
            if let Some(app) = APP.get() {
                let mut a = app.lock().unwrap();
                if a.journal.is_none() {
                    a.journal = journal;
                }
            }
            set_status_and_reload(hwnd, status);
            continue;
        }
        match &op {
            PendingOp::NewFolder(dir) => {
                let mut target = dir.join("New folder");
                let mut n = 2;
                while target.exists() {
                    target = dir.join(format!("New folder ({n})"));
                    n += 1;
                }
                let status = match std::fs::create_dir(&target) {
                    Ok(()) => {
                        queue_journal(undo::OpRecord::NewFolder {
                            path: target.clone(),
                            identity: undo::identity_of(&target),
                        });
                        format!("Created {}", target.display())
                    }
                    Err(e) => format!("Could not create {}: {e}", target.display()),
                };
                set_status_and_reload(hwnd, status);
                continue;
            }
            PendingOp::Rename(old, new) => {
                let status = match std::fs::rename(old, new) {
                    Ok(()) => {
                        queue_journal(undo::OpRecord::Rename {
                            from: old.clone(),
                            to: new.clone(),
                            identity: undo::identity_of(new),
                            manifest: if new.is_dir() {
                                Some(undo::manifest_of(new))
                            } else {
                                None
                            },
                        });
                        format!("Renamed to {}", new.display())
                    }
                    Err(e) => format!("Rename failed: {e}"),
                };
                set_status_and_reload(hwnd, status);
                continue;
            }
            _ => {}
        }
        let desc = match &op {
            // The status bar is one line; the question is not.
            PendingOp::DeleteForever(v) => format!("permanently delete {} item(s)", v.len()),
            _ => op.describe(),
        };
        if !confirm(hwnd, &op) {
            set_status_and_reload(hwnd, "Operation cancelled".to_string());
            continue;
        }
        if let PendingOp::Copy(paths, d) | PendingOp::Move(paths, d) = &op {
            let is_move = matches!(op, PendingOp::Move(..));
            // Refuse to start a second job while one is running so the
            // cancellation token and status stay unambiguous.
            let (busy, shared) = {
                let Some(app) = APP.get() else { break };
                let a = app.lock().unwrap();
                (a.op_cancel.is_some(), std::sync::Arc::clone(&a.shared))
            };
            if busy {
                set_status_and_reload(hwnd, "Another operation is already running".to_string());
                continue;
            }
            let token = fileops::CancellationToken::new();
            let job = fileops::Job {
                sources: paths.clone(),
                dest_dir: d.clone(),
                // Never overwrite: collisions become "name (n)" variants.
                policy: fileops::ConflictPolicy::Rename,
                is_move,
            };
            let (handle, rx) = fileops::start_job(job, token.clone());
            let done = std::sync::Arc::new(AtomicBool::new(false));
            {
                let Some(app) = APP.get() else { break };
                let mut a = app.lock().unwrap();
                a.op_cancel = Some(token);
                a.op_done = Some(std::sync::Arc::clone(&done));
                a.op_is_move = is_move;
                a.status = "Starting operation - Esc to cancel".to_string();
            }
            // Forwarder + reaper thread: the UI thread never blocks on the
            // job. Progress events go through the same Completion queue as
            // listings; the handle is joined here, never on the UI thread.
            std::thread::spawn(move || {
                let done = done;
                while let Ok(p) = rx.recv() {
                    let terminal = matches!(
                        p,
                        fileops::Progress::Completed { .. }
                            | fileops::Progress::Failed { .. }
                            | fileops::Progress::Cancelled { .. }
                    );
                    // Journal each committed transfer immediately (the UI
                    // thread flushes the journal outside the lock after every
                    // drain), so shutdown or a blocked worker cannot lose
                    // completed work, and the commit-time identity cannot be
                    // superseded by a later user replacement.
                    if let fileops::Progress::FileDone {
                        committed: Some(c), ..
                    } = &p
                    {
                        let entry = journal_entry_from_committed(c, is_move);
                        shared
                            .done
                            .lock()
                            .unwrap()
                            .push(Completion::OpReport(vec![entry]));
                    }
                    shared.done.lock().unwrap().push(Completion::OpEvent(p));
                    unsafe {
                        PostMessageW(hwnd, WM_APP_ASYNC, 0, 0);
                    }
                    if terminal {
                        break;
                    }
                }
                // Join off the UI thread; the report is status-only now that
                // journaling happens per commit.
                let _ = handle.join();
                shared.done.lock().unwrap().push(Completion::OpFinished);
                done.store(true, Ordering::SeqCst);
                unsafe {
                    PostMessageW(hwnd, WM_APP_ASYNC, 0, 0);
                }
            });
            continue;
        }
        let (code, aborted) = shell_op_ui(hwnd, &op);
        let status = if code == 0 && !aborted {
            format!("Completed: {desc}")
        } else {
            format!("Operation incomplete (code {code}, aborted={aborted})")
        };
        set_status_and_reload(hwnd, status);
    }
    OP_BUSY.store(false, Ordering::SeqCst);
}

/// Applies deferred EDIT text updates **after** the App lock has been released.
/// `SetWindowTextW` synchronously notifies the parent (`EN_CHANGE`), so doing it
/// under the non-reentrant lock deadlocked the UI thread.
/// Applies deferred window updates **after** the App lock has been released.
/// `SetWindowTextW`, `SetFocus` and `MoveWindow` can synchronously dispatch
/// messages back into the WndProc; doing any of them under the non-reentrant
/// lock deadlocked the UI thread.
fn flush_edits(hwnd: HWND) {
    let Some(app) = APP.get() else { return };
    let (
        cue,
        app_hwnd,
        edit,
        filter_edit,
        edit_rect,
        filter_rect,
        addr,
        filter,
        pa,
        pf,
        fe,
        ff,
        fm,
        geom,
        edit_visible,
    ) = {
        let mut a = app.lock().unwrap();
        if !a.pending_address
            && !a.pending_filter
            && !a.pending_focus_edit
            && !a.pending_focus_filter
            && !a.pending_focus_main
            && !a.pending_geometry
        {
            return;
        }
        let pa = a.pending_address;
        let pf = a.pending_filter;
        let fe = a.pending_focus_edit;
        let ff = a.pending_focus_filter;
        let fm = a.pending_focus_main;
        let geom = a.pending_geometry;
        a.pending_address = false;
        a.pending_filter = false;
        a.pending_focus_edit = false;
        a.pending_focus_filter = false;
        a.pending_focus_main = false;
        a.pending_geometry = false;
        let addr = if pa {
            a.address_override
                .take()
                .unwrap_or_else(|| short_path(&a.active_pane().path))
        } else {
            String::new()
        };
        let filter = a.active_pane().filter.clone();
        let cue = a.search_placeholder();
        let edit_visible = a.edit_visible;
        (
            cue,
            a.hwnd,
            a.edit,
            a.filter_edit,
            a.edit_rect,
            a.filter_rect,
            addr,
            filter,
            pa,
            pf,
            fe,
            ff,
            fm,
            geom,
            edit_visible,
        )
    };
    let _ = hwnd;
    let _ = app_hwnd;
    unsafe {
        // ShowWindow sends WM_SHOWWINDOW synchronously: outside the lock.
        if edit != 0 {
            ShowWindow(edit, if edit_visible { 5 } else { 0 }); // SW_SHOW / SW_HIDE
        }
        if geom {
            if edit != 0 {
                MoveWindow(
                    edit,
                    edit_rect.left,
                    edit_rect.top,
                    edit_rect.w(),
                    edit_rect.h(),
                    1,
                );
            }
            if filter_edit != 0 {
                MoveWindow(
                    filter_edit,
                    filter_rect.left + dscale(34),
                    filter_rect.top + (filter_rect.h() - dscale(20)) / 2,
                    filter_rect.w() - dscale(42),
                    dscale(20),
                    1,
                );
            }
        }
        if pa && edit != 0 {
            let w = wide(&addr);
            SetWindowTextW(edit, w.as_ptr());
        }
        if pf && filter_edit != 0 {
            let w = wide(&filter);
            SetWindowTextW(filter_edit, w.as_ptr());
        }
        if (pf || pa || geom) && filter_edit != 0 {
            let w = wide(&cue);
            SendMessageW(filter_edit, EM_SETCUEBANNER, 1, w.as_ptr() as LPARAM);
        }
        if fe && edit != 0 {
            SetFocus(edit);
            SendMessageW(edit, EM_SETSEL, 0, -1);
        }
        if ff && filter_edit != 0 {
            SetFocus(filter_edit);
            SendMessageW(filter_edit, EM_SETSEL, 0, -1);
        }
        if fm {
            SetFocus(app_hwnd);
        }
    }
}
fn make_fonts() -> Fonts {
    let face = wide("Segoe UI");
    let mono = wide("Consolas");
    unsafe {
        Fonts {
            body: CreateFontW(
                -dscale(16),
                0,
                0,
                0,
                FW_NORMAL,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                0,
                0,
                CLEARTYPE_QUALITY,
                0,
                face.as_ptr(),
            ),
            small: CreateFontW(
                -dscale(14),
                0,
                0,
                0,
                FW_NORMAL,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                0,
                0,
                CLEARTYPE_QUALITY,
                0,
                face.as_ptr(),
            ),
            tiny: CreateFontW(
                -dscale(11),
                0,
                0,
                0,
                FW_NORMAL,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                0,
                0,
                CLEARTYPE_QUALITY,
                0,
                face.as_ptr(),
            ),
            title: CreateFontW(
                -dscale(20),
                0,
                0,
                0,
                FW_SEMIBOLD,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                0,
                0,
                CLEARTYPE_QUALITY,
                0,
                face.as_ptr(),
            ),
            mono: CreateFontW(
                -dscale(15),
                0,
                0,
                0,
                FW_NORMAL,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                0,
                0,
                CLEARTYPE_QUALITY,
                0,
                mono.as_ptr(),
            ),
        }
    }
}

// ---------------------------------------------------------------------------
// Window plumbing
// ---------------------------------------------------------------------------

/// Text and background of the two EDIT controls, set while drawing.
static EDIT_TEXT: AtomicU32 = AtomicU32::new(0);
static EDIT_BACK: AtomicU32 = AtomicU32::new(0x00FF_FFFF);

fn set_edit_colors(text: u32, back: u32) {
    EDIT_TEXT.store(text, Ordering::Relaxed);
    EDIT_BACK.store(back, Ordering::Relaxed);
}

/// The system colors when Windows high contrast is on.
fn system_contrast() -> Option<Theme> {
    let mut hc = HighContrast {
        size: std::mem::size_of::<HighContrast>() as u32,
        flags: 0,
        scheme: std::ptr::null_mut(),
    };
    // SPI_GETHIGHCONTRAST, HCF_HIGHCONTRASTON
    let ok =
        unsafe { SystemParametersInfoW(0x42, hc.size, (&mut hc as *mut HighContrast).cast(), 0) };
    // Window, text, highlight, highlight text, gray text, hot light.
    (ok != 0 && hc.flags & 1 != 0)
        .then(|| Theme::contrast([5, 8, 13, 14, 17, 26].map(|i| unsafe { GetSysColor(i) })))
}

/// Matches the title bar to the theme.
fn set_title_bar(hwnd: HWND, dark: bool) {
    let value: i32 = dark.into();
    // DWMWA_USE_IMMERSIVE_DARK_MODE
    unsafe { DwmSetWindowAttribute(hwnd, 20, (&value as *const i32).cast(), 4) };
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // Submenus of the open Windows menu draw through their handler.
    if let Some(r) = shell::menu_message(msg, wp, lp) {
        return r;
    }
    let result = match msg {
        WM_SYSCOLORCHANGE | WM_SETTINGCHANGE => {
            if let Some(app) = APP.get() {
                let contrast = system_contrast();
                app.lock().unwrap().contrast = contrast;
                InvalidateRect(hwnd, std::ptr::null(), 1);
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        // Alt+Left, Alt+Right, Alt+Enter and Shift+F10 arrive as system keys.
        WM_SYSKEYDOWN if matches!(wp, VK_LEFT | VK_RIGHT) => {
            if let Some(app) = APP.get() {
                app.lock().unwrap().key(wp);
                run_pending(hwnd);
            }
            0
        }
        WM_SYSKEYDOWN if wp == VK_RETURN => {
            if let Some(app) = APP.get() {
                app.lock().unwrap().apply_menu(M_PROPERTIES);
                run_pending(hwnd);
            }
            0
        }
        WM_SYSKEYDOWN if wp == VK_F10 && GetKeyState(VK_SHIFT as i32) < 0 => {
            open_context_menu_from_keyboard(hwnd);
            0
        }
        WM_KEYDOWN if wp == VK_APPS => {
            open_context_menu_from_keyboard(hwnd);
            0
        }
        WM_TIMER => {
            if let Some(app) = APP.get() {
                match wp {
                    7 => {
                        // Icon cache poll: repaint only when icons arrived.
                        let (arrived, hwnd2) = {
                            let a = app.lock().unwrap();
                            let n = a.icons.drain().len();
                            a.icons.evict(512);
                            (n, a.hwnd)
                        };
                        if arrived > 0 {
                            unsafe { InvalidateRect(hwnd2, std::ptr::null(), 0) };
                        }
                    }
                    8 => {
                        // Periodic home data refresh while home is visible.
                        let stale = {
                            let a = app.lock().unwrap();
                            a.active_pane().home
                        };
                        if stale {
                            let a = app.lock().unwrap();
                            refresh_home_data(&a);
                        }
                    }
                    _ => {}
                }
            }
            0
        }
        WM_DESTROY => {
            // Cancel listings and any running transfer, then give the engine a
            // bounded window to finish cancelling: it removes partial files and
            // delivers its final report, so no completed work is lost and no
            // partial file is left behind on close. The App lock is never held
            // while waiting; the wait is capped at 2 seconds.
            let (token, done) = if let Some(app) = APP.get() {
                let a = app.lock().unwrap();
                for t in &a.tabs {
                    for p in &t.panes {
                        p.cancel.store(true, Ordering::Relaxed);
                    }
                }
                (a.op_cancel.clone(), a.op_done.clone())
            } else {
                (None, None)
            };
            if let Some(t) = &token {
                t.cancel();
            }
            if let Some(d) = &done {
                wait_for_job(d, std::time::Duration::from_millis(2000));
            }
            // Collect final completions (OpReport/OpFinished). Completed
            // transfers were already journaled per commit; this picks up
            // anything that committed during the bounded wait.
            let state = if let Some(app) = APP.get() {
                let mut a = app.lock().unwrap();
                a.drain_async();
                Some((a.state_path.clone(), a.snapshot_state()))
            } else {
                None
            };
            // All file I/O happens after the lock is released.
            if let Some((path, s)) = state {
                let _ = save_saved_state(&path, &s);
            }
            flush_journal();
            flush_recent();
            save_accent_if_dirty();
            save_pins_if_dirty();
            apply_recent_toggle();
            PostQuitMessage(0);
            0
        }
        WM_COMMAND => {
            let id = (wp & 0xFFFF) as i32;
            let code = ((wp >> 16) & 0xFFFF) as u32;
            if id == FILTER_ID && code == EN_CHANGE {
                if let Some(app) = APP.get() {
                    let mut a = app.lock().unwrap();
                    a.update_filter();
                }
            }
            0
        }
        WM_APP_ASYNC => {
            if let Some(app) = APP.get() {
                {
                    let mut a = app.lock().unwrap();
                    a.drain_async();
                }
                // Journal persistence and repaint happen after the lock is
                // released; neither may run while the App lock is held.
                flush_journal();
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if let Some(app) = APP.get() {
                let mut a = app.lock().unwrap();
                a.paint(hdc);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_SIZE => {
            if let Some(app) = APP.get() {
                let w = (lp as usize & 0xFFFF) as i32;
                let h = ((lp as usize >> 16) & 0xFFFF) as i32;
                let mut a = app.lock().unwrap();
                a.relayout(w, h);
            }
            0
        }
        WM_DPICHANGED => {
            let dpi = (wp & 0xFFFF) as i32;
            DPI.store(dpi.max(96), Ordering::Relaxed);
            let suggested = lp as *const RECT;
            if !suggested.is_null() {
                let rect = *(suggested);
                // No App lock is held here; the window move may dispatch WM_SIZE.
                SetWindowPos(
                    hwnd,
                    0,
                    rect.left,
                    rect.top,
                    rect.w(),
                    rect.h(),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            if let Some(app) = APP.get() {
                let mut a = app.lock().unwrap();
                a.fonts = make_fonts();
                let mut c = RECT::default();
                GetClientRect(hwnd, &mut c);
                a.relayout(c.w(), c.h());
            }
            0
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            if let Some(app) = APP.get() {
                let x = (lp as usize & 0xFFFF) as i16 as i32;
                let y = ((lp as usize >> 16) & 0xFFFF) as i16 as i32;
                {
                    let mut a = app.lock().unwrap();
                    a.click(x, y, msg == WM_LBUTTONDBLCLK);
                }
                run_pending(hwnd);
            }
            0
        }
        WM_KEYDOWN => {
            if let Some(app) = APP.get() {
                {
                    let mut a = app.lock().unwrap();
                    a.key(wp);
                }
                run_pending(hwnd);
            }
            0
        }
        WM_LBUTTONUP => {
            if let Some(app) = APP.get() {
                {
                    let mut a = app.lock().unwrap();
                    a.finish_drag();
                }
                run_pending(hwnd);
                if let Some(app) = APP.get() {
                    let a = app.lock().unwrap();
                    let _ = &a;
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            if let Some(app) = APP.get() {
                let x = (lp as usize & 0xFFFF) as i16 as i32;
                let y = ((lp as usize >> 16) & 0xFFFF) as i16 as i32;
                let mut a = app.lock().unwrap();
                a.mouse_move(x, y, (wp & 1) != 0);
            }
            0
        }
        WM_RBUTTONUP => {
            if let Some(app) = APP.get() {
                let x = (lp as usize & 0xFFFF) as i16 as i32;
                let y = ((lp as usize >> 16) & 0xFFFF) as i16 as i32;
                app.lock().unwrap().prepare_context(x, y);
                // Show the new selection before the menu opens over it.
                InvalidateRect(hwnd, std::ptr::null(), 0);
                UpdateWindow(hwnd);
                let mut at = POINT { x, y };
                ClientToScreen(hwnd, &mut at);
                open_context_menu(hwnd, at, false);
            }
            0
        }
        WM_DROPFILES => {
            let (paths, drop_pt) = read_hdrop(wp as isize);
            if !paths.is_empty() {
                if let Some(app) = APP.get() {
                    let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
                    {
                        let mut a = app.lock().unwrap();
                        let target = a
                            .drop_target_at(drop_pt.x, drop_pt.y)
                            .unwrap_or_else(|| a.active_pane().path.clone());
                        a.pending = Some(if shift {
                            PendingOp::Move(paths, target)
                        } else {
                            PendingOp::Copy(paths, target)
                        });
                    }
                    run_pending(hwnd);
                }
            }
            0
        }
        WM_CTLCOLOREDIT => {
            thread_local! {
                static BRUSH: std::cell::Cell<(u32, HBRUSH)> =
                    const { std::cell::Cell::new((0, 0)) };
            }
            let hdc = wp as HDC;
            let back = EDIT_BACK.load(Ordering::Relaxed);
            let brush = BRUSH.with(|b| {
                let (color, brush) = b.get();
                if brush != 0 && color == back {
                    return brush;
                }
                if brush != 0 {
                    DeleteObject(brush);
                }
                let brush = CreateSolidBrush(back);
                b.set((back, brush));
                brush
            });
            SetTextColor(hdc, EDIT_TEXT.load(Ordering::Relaxed));
            SetBkColor(hdc, back);
            brush
        }
        WM_MOUSEWHEEL => {
            if let Some(app) = APP.get() {
                let delta = (((wp >> 16) & 0xFFFF) as i16 as i32) / 120;
                let mut pt = POINT {
                    x: (lp as usize & 0xFFFF) as i16 as i32,
                    y: ((lp as usize >> 16) & 0xFFFF) as i16 as i32,
                };
                unsafe { ScreenToClient(hwnd, &mut pt) };
                let mut a = app.lock().unwrap();
                a.wheel(delta, pt.x, pt.y);
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    };
    if msg != WM_DESTROY && msg != 0x0082
    /* WM_NCDESTROY */
    {
        flush_edits(hwnd);
    }
    result
}

fn ops_bench() {
    let _ = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED) };
    let base = std::env::temp_dir().join(format!("lyfe-ops-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let src_a = base.join("src_a");
    let src_b = base.join("src_b");
    let dst_a = base.join("dst_a");
    let dst_b = base.join("dst_b");
    for d in [&src_a, &src_b, &dst_a, &dst_b] {
        std::fs::create_dir_all(d).unwrap();
    }
    const N: usize = 400;
    for i in 0..N {
        std::fs::write(src_a.join(format!("f{i}.bin")), vec![1u8; 4096]).unwrap();
        std::fs::write(src_b.join(format!("f{i}.bin")), vec![1u8; 4096]).unwrap();
    }
    let files_a: Vec<PathBuf> = std::fs::read_dir(&src_a)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    let files_b: Vec<PathBuf> = std::fs::read_dir(&src_b)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    let t = std::time::Instant::now();
    for f in &files_a {
        let target = dst_a.join(f.file_name().unwrap());
        std::fs::rename(f, target).unwrap();
    }
    let rename_time = t.elapsed();
    let t = std::time::Instant::now();
    let (code, aborted) = shell_op_raw(
        0,
        FO_MOVE,
        &files_b,
        Some(&dst_b),
        FOF_SILENT | FOF_NOCONFIRMATION | FOF_NOERRORUI,
    );
    let shell_time = t.elapsed();
    println!(
        "ops-bench ({N} files, 4 KiB, same volume): rename={:?} shell-move={:?} (code {code}, aborted={aborted})",
        rename_time, shell_time
    );
    let _ = std::fs::remove_dir_all(&base);
    unsafe { CoUninitialize() };
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Empty start means the home page (default on a fresh launch).
    let mut start = PathBuf::new();
    let mut force_home = false;
    let mut accent_override: Option<usize> = None;
    let mut minimized = false;
    let mut exit_after: Option<u64> = None;
    let mut render: Option<PathBuf> = None;
    let mut treemap = false;
    let mut no_session = false;
    let mut dpi_override: Option<i32> = None;
    let mut dark = false;
    let mut high_contrast = false;
    let mut overlay: Option<Overlay> = None;
    let mut hot: Option<usize> = None;
    let mut submenu: Option<String> = None;
    let mut shift = false;
    let mut size: Option<(i32, i32)> = None;
    let mut icons = false;
    let mut show_preview = false;
    let mut show_dual = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--minimized" => {
                minimized = true;
                i += 1;
            }
            "--treemap" => {
                treemap = true;
                i += 1;
            }
            "--dpi" => {
                dpi_override = args.get(i + 1).and_then(|s| s.parse().ok());
                i += 2;
            }
            "--dark" => {
                dark = true;
                i += 1;
            }
            "--high-contrast" => {
                high_contrast = true;
                i += 1;
            }
            // Headless render only: a right-click menu over the window.
            "--menu" => {
                overlay = args.get(i + 1).map(|k| Overlay {
                    kind: k.clone(),
                    hot: None,
                    submenu: None,
                    shift: false,
                });
                i += 2;
            }
            "--hot" => {
                hot = args.get(i + 1).and_then(|s| s.parse().ok());
                i += 2;
            }
            "--submenu" => {
                submenu = args.get(i + 1).cloned();
                i += 2;
            }
            "--shift" => {
                shift = true;
                i += 1;
            }
            "--size" => {
                size = args.get(i + 1).and_then(|s| {
                    let (w, h) = s.split_once('x')?;
                    Some((w.parse().ok()?, h.parse().ok()?))
                });
                i += 2;
            }
            "--home" => {
                force_home = true;
                i += 1;
            }
            "--accent" => {
                accent_override = args.get(i + 1).and_then(|s| s.parse().ok());
                i += 2;
            }
            "--icons" => {
                icons = true;
                i += 1;
            }
            "--preview" => {
                show_preview = true;
                i += 1;
            }
            "--dual" => {
                show_dual = true;
                i += 1;
            }
            "--no-session" => {
                no_session = true;
                i += 1;
            }
            "--exit-after-ms" => {
                exit_after = args.get(i + 1).and_then(|s| s.parse().ok());
                i += 2;
            }
            "--render" => {
                render = args.get(i + 1).map(PathBuf::from);
                i += 2;
            }
            other if !other.starts_with("--") => {
                start = PathBuf::from(other);
                i += 1;
            }
            _ => i += 1,
        }
    }
    if args.iter().any(|a| a == "--ops-bench") {
        ops_bench();
        return;
    }
    if let Some(out) = render {
        if let Some(d) = dpi_override {
            DPI.store(d.max(48), Ordering::Relaxed);
        }
        let mut app = App::new(0, 0, 0, start, true, false);
        app.dark = dark;
        if let Some(a) = accent_override {
            app.accent = a.min(3);
        }
        if force_home {
            app.tabs[0].panes[0] = Pane::new_home();
            app.tabs[0].panes[1] = Pane::new_home();
        }
        app.preview = show_preview;
        app.tabs[0].dual = show_dual;
        if treemap {
            app.tabs[0].panes[0].prefs.view = ViewMode::Treemap;
        } else if icons {
            app.tabs[0].panes[0].prefs.view = ViewMode::Icons;
        }
        if high_contrast {
            app.contrast = Some(Theme::contrast_black());
        }
        if let Some(o) = &mut overlay {
            o.hot = hot;
            o.submenu = submenu;
            o.shift = shift;
        }
        // The default size grows with the DPI, like a real window.
        let (w, h) = size.unwrap_or((dscale(1200), dscale(760)));
        app.relayout(w, h);
        if overlay.is_none() {
            if let Some(i) = app.active_pane().entries.iter().position(|e| !e.is_dir) {
                app.active_pane_mut().sel.single(i);
            }
        }
        prefetch_icons(&app);
        // A first pass asks for every icon on screen at its drawn size.
        let _ = render_to_bmp(&mut app, &out, w, h, overlay.as_ref());
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(25));
            app.icons.drain();
        }
        match render_to_bmp(&mut app, &out, w, h, overlay.as_ref()) {
            Ok(()) => println!("rendered {}", out.display()),
            Err(e) => eprintln!("render failed: {e}"),
        }
        return;
    }
    unsafe {
        // OLE rather than plain COM: the shell menu's Copy and Cut need it.
        let _ = OleInitialize(std::ptr::null_mut());
        // Per-monitor-v2 awareness when available; the layout still uses
        // fixed metrics, so scaling is a documented follow-up.
        if SetProcessDpiAwarenessContext(-4) == 0 {
            SetProcessDPIAware();
        }
        let instance = GetModuleHandleW(std::ptr::null());
        let class = wide("LyfeExplorerPrototype");
        let title = wide("Explorer - LyfeOS");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: 0,
            hCursor: LoadCursorW(0, IDC_ARROW as usize as *const u16),
            hbrBackground: 0,
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
        };
        if RegisterClassW(&wc) == 0 {
            MessageBoxW(
                0,
                wide("RegisterClassW failed").as_ptr(),
                wide("Explorer").as_ptr(),
                MB_ICONERROR,
            );
            return;
        }
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1440,
            900,
            0,
            0,
            instance,
            std::ptr::null_mut(),
        );
        if hwnd == 0 {
            MessageBoxW(
                0,
                wide("CreateWindowExW failed").as_ptr(),
                wide("Explorer").as_ptr(),
                MB_ICONERROR,
            );
            return;
        }
        DPI.store(GetDpiForWindow(hwnd).max(96) as i32, Ordering::Relaxed);
        if let Some(d) = dpi_override {
            DPI.store(d.max(48), Ordering::Relaxed);
        }
        DragAcceptFiles(hwnd, 1);
        // Icon cache poll (250 ms) and home data refresh (20 s) timers.
        SetTimer(hwnd, 7, 250, std::ptr::null());
        SetTimer(hwnd, 8, 20000, std::ptr::null());
        let edit = CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL,
            10,
            10,
            200,
            22,
            hwnd,
            EDIT_ID as HMENU,
            instance,
            std::ptr::null_mut(),
        );
        let filter_edit = CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL,
            10,
            10,
            150,
            22,
            hwnd,
            FILTER_ID as HMENU,
            instance,
            std::ptr::null_mut(),
        );
        // The address field appears only on demand (Ctrl+L, strip click, rename).
        ShowWindow(edit, 0); // SW_HIDE
        let mut app = App::new(hwnd, edit, filter_edit, start, false, !no_session);
        app.contrast = system_contrast();
        app.pending_filter = true;
        let mut client = RECT::default();
        GetClientRect(hwnd, &mut client);
        app.relayout(client.w(), client.h());
        let _ = APP.set(Mutex::new(app));
        ShowWindow(hwnd, if minimized { SW_MINIMIZE } else { SW_SHOW });
        UpdateWindow(hwnd);
        if let Some(ms) = exit_after {
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(ms));
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            });
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            // The EDIT children would otherwise trap Tab/Escape.
            if msg.message == WM_KEYDOWN && (msg.hwnd == edit || msg.hwnd == filter_edit) {
                if msg.wParam == VK_ESCAPE || msg.wParam == VK_TAB {
                    SetFocus(hwnd);
                    continue;
                }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        CoUninitialize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, group: DateGroup) -> Entry {
        Entry {
            name: name.to_string(),
            path: PathBuf::from(name),
            is_dir: false,
            size: 1,
            allocated: None,
            modified_local: 0,
            group,
            kind: String::new(),
        }
    }

    #[test]
    fn groups_are_contiguous_and_counted() {
        let entries = vec![
            entry("a", DateGroup::Today),
            entry("b", DateGroup::Today),
            entry("c", DateGroup::Yesterday),
            entry("d", DateGroup::Older),
        ];
        let groups = group_entries(&entries);
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0], (DateGroup::Today, 0, 2));
        assert_eq!(groups[1], (DateGroup::Yesterday, 2, 1));
        assert_eq!(groups[2], (DateGroup::Older, 3, 1));
    }

    #[test]
    fn pane_split_honours_dual_and_preview() {
        let client = RECT::new(0, 0, 1440, 900);
        let dual = pane_rects(client, true, true);
        // 1440 - sidebar 232 - gutters 24 - preview 300+8 - pane gap 8, halved.
        assert_eq!(dual[0].w(), 434);
        assert_eq!(dual[0].right + 8, dual[1].left);
        assert_eq!(dual[1].w(), 434);
        let single = pane_rects(client, false, false);
        assert_eq!(single[0].w(), 1184);
        assert_eq!(single[1].w(), 0);
        let no_preview = pane_rects(client, true, false);
        assert_eq!(no_preview[0].w(), 588);
    }

    #[test]
    fn sizes_are_human_readable() {
        assert_eq!(fmt_size(0), "0 B");
        assert_eq!(fmt_size(1023), "1023 B");
        assert_eq!(fmt_size(1024), "1.0 KB");
        assert_eq!(fmt_size(5 * 1024 * 1024 * 1024), "5.0 GB");
    }
}

#[cfg(test)]
mod phase5_tests {
    use super::*;

    #[test]
    fn selection_click_extend_and_toggle() {
        let mut s = Selection::default();
        s.click(3, false, false, 10);
        assert_eq!(s.indices(), vec![3]);
        s.click(5, false, true, 10);
        assert_eq!(s.indices(), vec![3, 4, 5]);
        s.click(4, true, false, 10);
        assert_eq!(s.indices(), vec![3, 5]);
        s.move_by(-5, false, 10);
        assert_eq!(s.focused(), Some(0));
        s.select_all(4);
        assert_eq!(s.count(), 4);
        s.retain(2);
        assert_eq!(s.count(), 2);
    }

    #[test]
    fn saved_state_roundtrip_and_corrupt_input() {
        let mut s = SavedState::default();
        s.tabs.push(SavedTab {
            left: PathBuf::from(r"C:\a"),
            right: PathBuf::from(r"D:\b"),
            active: 1,
            dual: false,
        });
        s.bookmarks.push(PathBuf::from(r"C:\x"));
        s.prefs.insert(
            PathBuf::from(r"C:\a"),
            ViewPrefs {
                group: false,
                sort: SortKey::Size,
                asc: false,
                view: ViewMode::Treemap,
            },
        );
        let p = std::env::temp_dir().join(format!("lyfe-state-{}.txt", std::process::id()));
        save_saved_state(&p, &s).unwrap();
        let back = load_saved_state(&p);
        assert_eq!(back.tabs.len(), 1);
        assert_eq!(back.tabs[0].left, PathBuf::from(r"C:\a"));
        assert_eq!(back.tabs[0].active, 1);
        assert_eq!(back.bookmarks, vec![PathBuf::from(r"C:\x")]);
        let v = back.prefs.get(&PathBuf::from(r"C:\a")).unwrap();
        assert_eq!(
            (v.group, v.sort, v.asc, v.view),
            (false, SortKey::Size, false, ViewMode::Treemap)
        );
        std::fs::write(&p, b"garbage\t\t\t\npref\tonly\n").unwrap();
        let bad = load_saved_state(&p);
        assert!(bad.tabs.is_empty());
        std::fs::remove_file(p).ok();
    }

    #[test]
    fn crumbs_split_drive_and_components() {
        let c = crumbs(Path::new(r"C:\Program Files\A"));
        assert_eq!(c.len(), 3);
        assert_eq!(c[0].0, "C:\\");
        assert_eq!(c[0].1, PathBuf::from(r"C:\"));
        assert_eq!(c[1].0, "Program Files");
        assert_eq!(c[2].1, PathBuf::from(r"C:\Program Files\A"));
    }

    #[test]
    fn columns_never_overlap() {
        for width in [200, 400, 600, 1200] {
            let row = RECT::new(0, 0, width, 20);
            let c = columns(row);
            for pair in c.windows(2) {
                assert!(pair[0].right <= pair[1].left, "width {width}");
            }
            assert!(c[0].w() > 0 && c[3].right <= row.right, "width {width}");
        }
    }
}

#[cfg(test)]
mod bughunt_tests {
    use super::*;

    #[test]
    fn pre_1970_timestamps_are_preserved() {
        let t = std::time::UNIX_EPOCH - std::time::Duration::from_secs(86_400);
        let ft = system_time_to_ft(t);
        let expected = 11_644_473_600i64 * 10_000_000 - 86_400 * 10_000_000;
        assert_eq!(
            ft, expected,
            "a date before 1970 must not collapse to the epoch"
        );
    }
}

#[cfg(test)]
mod bughunt_size_tests {
    use super::*;

    #[test]
    fn exabyte_range_does_not_stop_at_petabytes() {
        assert_eq!(fmt_size(u64::MAX), "16.0 EB");
        assert_eq!(fmt_size(1 << 60), "1.0 EB");
    }
}

#[cfg(test)]
mod fileops_tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("lyfe-op-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn fast_move_renames_within_a_volume() {
        let root = tmp("fast");
        let src = root.join("src");
        let dst = root.join("dst");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        let f = src.join("a.bin");
        std::fs::write(&f, vec![7u8; 4096]).unwrap();
        let (moved, rest) = fast_move(&[f.clone()], &dst);
        assert_eq!((moved, rest.len()), (1, 0));
        assert!(!f.exists());
        assert_eq!(std::fs::read(dst.join("a.bin")).unwrap(), vec![7u8; 4096]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fast_move_leaves_collisions_and_other_volumes_for_the_shell() {
        let root = tmp("collision");
        let src = root.join("src");
        let dst = root.join("dst");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        let f = src.join("a.bin");
        std::fs::write(&f, b"new").unwrap();
        std::fs::write(dst.join("a.bin"), b"old").unwrap();
        let (moved, rest) = fast_move(&[f.clone()], &dst);
        assert_eq!((moved, rest.len()), (0, 1));
        assert_eq!(
            std::fs::read(dst.join("a.bin")).unwrap(),
            b"old",
            "no silent overwrite"
        );
        if Path::new(r"D:\").exists() {
            let (moved, rest) = fast_move(&[f], Path::new(r"D:\LyfeOS\cache"));
            assert_eq!((moved, rest.len()), (0, 1), "cross-volume is not a rename");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn shell_copy_preserves_bytes_and_does_not_overwrite_on_collision() {
        let _ = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED) };
        let root = tmp("shell");
        let src = root.join("src");
        let dst = root.join("dst");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        let payload: Vec<u8> = (0..65536).map(|i| (i % 251) as u8).collect();
        std::fs::write(src.join("big.bin"), &payload).unwrap();
        let (code, aborted) = shell_op_raw(
            0,
            FO_COPY,
            &[src.join("big.bin")],
            Some(&dst),
            FOF_SILENT | FOF_NOCONFIRMATION | FOF_NOERRORUI,
        );
        assert_eq!((code, aborted), (0, false));
        assert_eq!(std::fs::read(dst.join("big.bin")).unwrap(), payload);
        // Collision: the existing destination must survive and a second name appears.
        std::fs::write(dst.join("big.bin"), b"keep").unwrap();
        let (code, _) = shell_op_raw(
            0,
            FO_COPY,
            &[src.join("big.bin")],
            Some(&dst),
            FOF_SILENT | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_RENAMEONCOLLISION,
        );
        assert_eq!(code, 0);
        assert_eq!(std::fs::read(dst.join("big.bin")).unwrap(), b"keep");
        assert_eq!(std::fs::read_dir(&dst).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(&root);
        unsafe { CoUninitialize() };
    }

    #[test]
    fn shell_cross_volume_copy_preserves_bytes() {
        if !Path::new(r"D:\").exists() {
            return;
        }
        let _ = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED) };
        let root = tmp("cross");
        let src = root.join("src.bin");
        let payload: Vec<u8> = (0..65536).map(|i| (i % 97) as u8).collect();
        std::fs::write(&src, &payload).unwrap();
        let dst = PathBuf::from(format!(r"D:\LyfeOS\cache\op-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dst);
        std::fs::create_dir_all(&dst).unwrap();
        let (code, aborted) = shell_op_raw(
            0,
            FO_COPY,
            &[src],
            Some(&dst),
            FOF_SILENT | FOF_NOCONFIRMATION | FOF_NOERRORUI,
        );
        assert_eq!((code, aborted), (0, false));
        assert_eq!(std::fs::read(dst.join("src.bin")).unwrap(), payload);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&dst);
        unsafe { CoUninitialize() };
    }
}

#[cfg(test)]
mod dpi_tests {
    use super::*;

    #[test]
    fn dpi_rounding_is_proportional() {
        assert_eq!(dscale_at(26, 96), 26);
        assert_eq!(dscale_at(26, 144), 39);
        assert_eq!(dscale_at(26, 192), 52);
        assert_eq!(dscale_at(0, 192), 0);
        assert_eq!(dscale_at(100, 120), 125);
    }
}

#[cfg(test)]
mod hdrop_tests {
    use super::*;

    #[test]
    fn hdrop_paths_are_parsed_and_freed() {
        let path = std::env::temp_dir().join("lyfe-hdrop-test.txt");
        let name: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
        let bytes = name.len() * 2;
        let h = unsafe { GlobalAlloc(0x42, 20 + bytes) }; // MOVEABLE | ZEROINIT
        let p = unsafe { GlobalLock(h) } as *mut u8;
        unsafe {
            (p as *mut u32).write_unaligned(20);
            std::ptr::write_bytes(p.add(4), 0, 12); // POINT + fNC
            (p.add(16) as *mut u32).write_unaligned(1); // fWide
            std::ptr::copy_nonoverlapping(name.as_ptr() as *const u8, p.add(20), bytes);
            GlobalUnlock(h);
        }
        let (paths, _) = read_hdrop(h);
        assert_eq!(paths, vec![path]);
    }
}

#[cfg(test)]
mod datasafety_tests {
    //! Regression tests for the independent-review must-fix items:
    //! undo identity validation, directory/cross-volume undo, partial
    //! completion journaling, commit-time identity capture, and the
    //! bounded shutdown wait.
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("lyfe-ds-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    /// Root of a writable volume different from the temp volume, for the
    /// cross-volume refusal test. Override with LYFE_TEST_ALT_VOLUME.
    /// Returns None when no second writable volume exists.
    fn alt_volume_root() -> Option<PathBuf> {
        if let Ok(p) = std::env::var("LYFE_TEST_ALT_VOLUME") {
            let p = PathBuf::from(p);
            if p.is_dir() {
                return Some(p);
            }
        }
        let temp_prefix = std::env::temp_dir()
            .components()
            .next()
            .map(|c| c.as_os_str().to_owned())?;
        for letter in b'D'..=b'Z' {
            let root = PathBuf::from(format!("{}:\\", letter as char));
            if root.components().next().map(|c| c.as_os_str()) == Some(temp_prefix.as_os_str()) {
                continue;
            }
            let probe = root.join(format!("lyfe-xv-probe-{}", std::process::id()));
            match std::fs::create_dir(&probe) {
                Ok(()) => {
                    let _ = std::fs::remove_dir(&probe);
                    return Some(root);
                }
                Err(_) => continue,
            }
        }
        None
    }

    /// Every committed transfer in a job's event stream, in order.
    fn committed_of(events: &[fileops::Progress]) -> Vec<fileops::Committed> {
        events
            .iter()
            .filter_map(|p| match p {
                fileops::Progress::FileDone {
                    committed: Some(c), ..
                } => Some(c.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn committed_events_carry_commit_time_identity() {
        let d = tmp("events");
        let a = d.join("a.txt");
        let b = d.join("b.txt");
        std::fs::write(&a, b"aaa").unwrap();
        std::fs::write(&b, b"bbb").unwrap();
        let out = d.join("out");
        std::fs::create_dir_all(&out).unwrap();
        // A pre-existing destination forces a Skip for b.
        std::fs::write(out.join("b.txt"), b"old").unwrap();
        let job = fileops::Job {
            sources: vec![a.clone(), b.clone()],
            dest_dir: out.clone(),
            policy: fileops::ConflictPolicy::Skip,
            is_move: false,
        };
        let (h, rx) = fileops::start_job(job, fileops::CancellationToken::new());
        let events: Vec<_> = rx.into_iter().collect();
        let _ = h.join();
        let committed = committed_of(&events);
        // Only the completed transfer commits; the skipped one never does.
        assert_eq!(committed.len(), 1);
        let c = &committed[0];
        assert_eq!(c.dst, out.join("a.txt").canonicalize().unwrap());
        // Identity was captured at commit time and still matches the file.
        assert_eq!(c.identity, undo::identity_of(&c.dst));
        assert!(c.identity.is_some());
        assert!(c.manifest.is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn commit_time_identity_survives_later_replacement() {
        // Review must-fix: identities captured after the job joins can record
        // a user replacement made while a later file was still transferring,
        // authorizing its own deletion by undo.
        let d = tmp("commitid");
        let a = d.join("a.txt");
        let big = d.join("big.bin");
        std::fs::write(&a, b"original-A").unwrap();
        std::fs::write(&big, vec![7u8; 64 * 1024 * 1024]).unwrap();
        let out = d.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let job = fileops::Job {
            sources: vec![a.clone(), big.clone()],
            dest_dir: out.clone(),
            policy: fileops::ConflictPolicy::Skip,
            is_move: false,
        };
        let token = fileops::CancellationToken::new();
        let (h, rx) = fileops::start_job(job, token.clone());
        // Wait until a.txt commits, then replace it at the destination while
        // big.bin is still transferring.
        let mut committed_a: Option<fileops::Committed> = None;
        while let Ok(p) = rx.recv() {
            if let fileops::Progress::FileDone {
                committed: Some(c), ..
            } = &p
            {
                if c.src.ends_with("a.txt") {
                    committed_a = Some(c.clone());
                    break;
                }
            }
        }
        let c = committed_a.expect("a.txt must commit first");
        let dst_a = out.join("a.txt");
        // Different size on purpose: a same-size rewrite's mtime write-back
        // can lag under load, which would make the mismatch timing-dependent.
        std::fs::write(&dst_a, b"REPLACED-A-SIZE").unwrap();
        token.cancel();
        let _rest: Vec<_> = rx.into_iter().collect();
        let _ = h.join();
        // The recorded identity is the commit-time one, not the replacement's.
        assert_ne!(c.identity, undo::identity_of(&c.dst));
        // Journaling that record and pressing undo must refuse, preserving
        // the user's replacement.
        let state = d.join("state");
        let mut j = undo::UndoJournal::new(&state).unwrap();
        let entry = journal_entry_from_committed(&c, false);
        j.push(journal_record(&entry)).unwrap();
        let err = j.undo_last().unwrap_err();
        assert!(err.contains("modified or replaced"), "{err}");
        assert_eq!(std::fs::read(&dst_a).unwrap(), b"REPLACED-A-SIZE");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn same_size_replacement_with_controlled_mtime_is_refused() {
        // Deterministic same-size replacement coverage: the mtime is set
        // explicitly via File::set_modified, so the identity mismatch does
        // not depend on filesystem write-back timing.
        let d = tmp("samesize");
        let a = d.join("a.txt");
        std::fs::write(&a, b"original-A").unwrap();
        let out = d.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let job = fileops::Job {
            sources: vec![a.clone()],
            dest_dir: out.clone(),
            policy: fileops::ConflictPolicy::Skip,
            is_move: false,
        };
        let (h, rx) = fileops::start_job(job, fileops::CancellationToken::new());
        let events: Vec<_> = rx.into_iter().collect();
        let _ = h.join();
        let committed = committed_of(&events);
        assert_eq!(committed.len(), 1);
        let c = &committed[0];
        let dst_a = out.join("a.txt");
        // Same-size replacement (10 bytes -> 10 bytes)...
        std::fs::write(&dst_a, b"REPLACED-A").unwrap();
        // ...with an explicitly controlled mtime, distinct from commit time.
        let commit_mtime = match c.identity {
            Some((_, m, _)) => m,
            None => panic!("commit identity must be recorded"),
        };
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(&dst_a)
            .unwrap();
        file.set_modified(
            std::time::UNIX_EPOCH
                + std::time::Duration::from_nanos((commit_mtime + 60_000_000_000) as u64),
        )
        .unwrap();
        drop(file);
        let now = undo::identity_of(&c.dst);
        assert_eq!(now.map(|i| i.0), Some(10), "size must be unchanged");
        assert_ne!(
            c.identity, now,
            "commit-time identity must differ from the replacement"
        );
        // Undo refuses and the replacement bytes survive.
        let state = d.join("state");
        let mut j = undo::UndoJournal::new(&state).unwrap();
        let entry = journal_entry_from_committed(c, false);
        j.push(journal_record(&entry)).unwrap();
        let err = j.undo_last().unwrap_err();
        assert!(err.contains("modified or replaced"), "{err}");
        assert_eq!(std::fs::read(&dst_a).unwrap(), b"REPLACED-A");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn directory_move_single_root_record_undoes_whole_tree() {
        // A same-volume directory move must commit ONE root record with a
        // manifest, and the real journal pipeline must undo the whole tree.
        let d = tmp("dirtree");
        let src = d.join("tree");
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("sub/one.txt"), b"1").unwrap();
        std::fs::write(src.join("two.txt"), b"2").unwrap();
        let out = d.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let job = fileops::Job {
            sources: vec![src.clone()],
            dest_dir: out.clone(),
            policy: fileops::ConflictPolicy::Skip,
            is_move: true,
        };
        let (h, rx) = fileops::start_job(job, fileops::CancellationToken::new());
        let events: Vec<_> = rx.into_iter().collect();
        let report = h.join().unwrap().expect("report");
        assert!(matches!(
            events.last(),
            Some(fileops::Progress::Completed { .. })
        ));
        assert_eq!(
            report.files.len(),
            1,
            "directory move must record a single root entry: {:?}",
            report.files
        );
        let committed = committed_of(&events);
        assert_eq!(committed.len(), 1, "one commit event for the whole tree");
        let c = &committed[0];
        let dst = out.join("tree").canonicalize().unwrap();
        assert_eq!(c.dst, dst);
        let manifest = c
            .manifest
            .as_ref()
            .expect("directory commit carries a manifest");
        assert_eq!(manifest.len(), 3); // sub, sub/one.txt, two.txt
        assert!(!src.exists() && dst.join("sub/one.txt").exists());

        let state = d.join("state");
        let mut j = undo::UndoJournal::new(&state).unwrap();
        let entry = journal_entry_from_committed(c, true);
        j.push(journal_record(&entry)).unwrap();
        drop(j);
        // Reload from disk: the manifest must survive the journal roundtrip.
        let mut j = undo::UndoJournal::new(&state).unwrap();
        let msg = j.undo_last().unwrap();
        assert!(msg.contains("Undid"), "{msg}");
        assert_eq!(std::fs::read(src.join("sub/one.txt")).unwrap(), b"1");
        assert_eq!(std::fs::read(src.join("two.txt")).unwrap(), b"2");
        assert!(!dst.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn directory_manifest_mismatch_is_refused() {
        // Review must-fix: editing a nested file need not change the root
        // directory's mtime; the commit-time manifest must catch it.
        let d = tmp("manifest");
        let src = d.join("tree");
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("sub/one.txt"), b"1").unwrap();
        let out = d.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let job = fileops::Job {
            sources: vec![src.clone()],
            dest_dir: out.clone(),
            policy: fileops::ConflictPolicy::Skip,
            is_move: true,
        };
        let (h, rx) = fileops::start_job(job, fileops::CancellationToken::new());
        let events: Vec<_> = rx.into_iter().collect();
        let _ = h.join();
        let committed = committed_of(&events);
        assert_eq!(committed.len(), 1);
        let dst = out.join("tree").canonicalize().unwrap();

        let state = d.join("state");
        let mut j = undo::UndoJournal::new(&state).unwrap();
        let entry = journal_entry_from_committed(&committed[0], true);
        j.push(journal_record(&entry)).unwrap();
        // The user edits a nested file after the move.
        std::fs::write(dst.join("sub/one.txt"), b"EDITED").unwrap();
        let err = j.undo_last().unwrap_err();
        assert!(err.contains("contents changed"), "{err}");
        // The tree stays at the destination with the edit intact.
        assert_eq!(std::fs::read(dst.join("sub/one.txt")).unwrap(), b"EDITED");
        assert!(!src.exists());
        assert!(!j.can_undo());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn cross_volume_undo_is_refused_without_touching_data() {
        // Destination on D:, original parent on C: (temp): rename cannot cross
        // volumes, so undo must refuse cleanly and discard the record.
        let c_src_parent = tmp("xv-src");
        let Some(alt) = alt_volume_root() else {
            eprintln!(
                "skipping cross-volume test: no second writable volume (set LYFE_TEST_ALT_VOLUME to run it)"
            );
            return;
        };
        let d_root = alt.join(format!("lyfe-ds-xv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d_root);
        std::fs::create_dir_all(&d_root).unwrap();
        let dst = d_root.join("file.txt");
        std::fs::write(&dst, b"precious").unwrap();
        let src = c_src_parent.join("gone").join("file.txt");
        std::fs::create_dir_all(src.parent().unwrap()).unwrap();

        let state = tmp("xv-state");
        let mut j = undo::UndoJournal::new(&state).unwrap();
        j.push(undo::OpRecord::Move {
            src: src.clone(),
            dst: dst.clone(),
            identity: undo::identity_of(&dst),
            manifest: None,
        })
        .unwrap();
        let err = j.undo_last().unwrap_err();
        assert!(
            err.to_lowercase().contains("cross-volume"),
            "unexpected error: {err}"
        );
        assert!(err.contains("discarded"), "{err}");
        // Data untouched, unusable record no longer blocks history.
        assert_eq!(std::fs::read(&dst).unwrap(), b"precious");
        assert!(!j.can_undo());
        let _ = std::fs::remove_dir_all(&d_root);
        let _ = std::fs::remove_dir_all(&c_src_parent);
        let _ = std::fs::remove_dir_all(&state);
    }

    #[test]
    fn move_identity_mismatch_never_overwrites_replacement() {
        let d = tmp("moveid");
        let src = d.join("src.txt");
        let dst = d.join("dst.txt");
        std::fs::write(&src, b"original").unwrap();
        std::fs::rename(&src, &dst).unwrap();
        let state = d.join("state");
        let mut j = undo::UndoJournal::new(&state).unwrap();
        j.push(undo::OpRecord::Move {
            src: src.clone(),
            dst: dst.clone(),
            identity: undo::identity_of(&dst),
            manifest: None,
        })
        .unwrap();
        // User replaces the moved file after the operation (same size).
        std::fs::write(&dst, b"REPLACED").unwrap();
        let err = j.undo_last().unwrap_err();
        assert!(err.contains("modified or replaced"), "{err}");
        assert_eq!(std::fs::read(&dst).unwrap(), b"REPLACED");
        assert!(!src.exists(), "undo must not recreate the source");
        assert!(!j.can_undo());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn newfolder_recreate_is_refused() {
        // Review must-fix: NewFolder undo used to remove any empty folder at
        // the path, including an unrelated replacement.
        let d = tmp("newfolder");
        let path = d.join("made");
        std::fs::create_dir(&path).unwrap();
        let state = d.join("state");
        let mut j = undo::UndoJournal::new(&state).unwrap();
        j.push(undo::OpRecord::NewFolder {
            path: path.clone(),
            identity: undo::identity_of(&path),
        })
        .unwrap();
        // User deletes the folder and recreates an unrelated one at the path.
        std::fs::remove_dir(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let err = j.undo_last().unwrap_err();
        assert!(err.contains("recreated"), "{err}");
        assert!(path.exists(), "the replacement folder must survive");
        assert!(!j.can_undo());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn bounded_wait_returns_promptly() {
        let done = AtomicBool::new(true);
        let t0 = std::time::Instant::now();
        assert!(wait_for_job(&done, std::time::Duration::from_millis(500)));
        assert!(t0.elapsed().as_millis() < 100);

        let never = AtomicBool::new(false);
        let t0 = std::time::Instant::now();
        assert!(!wait_for_job(&never, std::time::Duration::from_millis(120)));
        let elapsed = t0.elapsed().as_millis();
        assert!(elapsed >= 100 && elapsed < 1000, "elapsed {elapsed} ms");
    }
}

#[cfg(test)]
mod permanent_delete_tests {
    use super::*;

    const SILENT: u16 = FOF_SILENT | FOF_NOERRORUI | FOF_NOCONFIRMATION;

    fn fixture(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("explorer-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn only_shift_makes_a_delete_permanent() {
        let paths = vec![PathBuf::from(r"C:\a\one.txt")];
        assert!(matches!(
            delete_op(paths.clone(), false),
            PendingOp::Delete(_)
        ));
        assert!(matches!(
            delete_op(paths, true),
            PendingOp::DeleteForever(_)
        ));
    }

    #[test]
    fn a_permanent_delete_never_goes_to_the_recycle_bin() {
        let paths = vec![PathBuf::from(r"C:\a\one.txt")];
        let (func, _, _, flags) = shell_params(&delete_op(paths.clone(), true)).unwrap();
        assert_eq!(func, FO_DELETE);
        assert_eq!(flags & FOF_ALLOWUNDO, 0);
        // Explorer asks itself, so Windows must not ask a second time.
        assert_ne!(flags & FOF_NOCONFIRMATION, 0);
        let (_, _, _, flags) = shell_params(&delete_op(paths, false)).unwrap();
        assert_ne!(flags & FOF_ALLOWUNDO, 0);
    }

    #[test]
    fn the_question_names_the_items_and_says_there_is_no_way_back() {
        let one = delete_op(vec![PathBuf::from(r"C:\a\one.txt")], true).describe();
        assert!(
            one.contains("one.txt") && one.contains("cannot be undone"),
            "{one}"
        );
        let many = (0..14)
            .map(|i| PathBuf::from(format!(r"C:\a\file{i}.txt")))
            .collect();
        let many = delete_op(many, true).describe();
        assert!(
            many.contains("14 items") && many.contains("file0.txt"),
            "{many}"
        );
        assert!(
            many.contains("file9.txt") && !many.contains("file10.txt"),
            "{many}"
        );
        assert!(
            many.contains("and 4 more") && many.contains("cannot be undone"),
            "{many}"
        );
    }

    #[test]
    fn deletes_files_and_folders_but_not_what_a_junction_points_at() {
        let _ = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED) };
        let root = fixture("forever");
        let outside = root.join("outside");
        let folder = root.join("folder");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::create_dir_all(folder.join("inner")).unwrap();
        std::fs::write(outside.join("keep.txt"), b"keep").unwrap();
        std::fs::write(folder.join("inner").join("x.txt"), b"x").unwrap();
        std::fs::write(root.join("file.txt"), b"x").unwrap();
        let linked = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(folder.join("link"))
            .arg(&outside)
            .output()
            .unwrap();
        assert!(linked.status.success(), "{linked:?}");
        let op = delete_op(vec![root.join("file.txt"), folder.clone()], true);
        let (func, paths, to, flags) = shell_params(&op).unwrap();
        assert_eq!(shell_op_raw(0, func, paths, to, flags | SILENT), (0, false));
        assert!(!root.join("file.txt").exists() && !folder.exists());
        assert_eq!(std::fs::read(outside.join("keep.txt")).unwrap(), b"keep");
        let _ = std::fs::remove_dir_all(&root);
        unsafe { CoUninitialize() };
    }
}

#[cfg(test)]
mod context_menu_tests {
    use super::*;

    fn all(m: &menu::Model) -> Vec<menu::Item> {
        let mut v: Vec<menu::Item> = m.actions.iter().chain(&m.items).cloned().collect();
        for i in m.items.iter() {
            v.extend(i.submenu.iter().cloned());
        }
        v
    }

    fn contexts() -> Vec<MenuCtx> {
        let mut v = Vec::new();
        for has_sel in [false, true] {
            for sel_is_dir in [false, true] {
                for can_paste in [false, true] {
                    for shift in [false, true] {
                        v.push(MenuCtx {
                            has_sel,
                            sel_is_dir,
                            can_paste,
                            shift,
                            favorite: sel_is_dir.then_some(false),
                            ..MenuCtx::default()
                        });
                    }
                }
            }
        }
        v
    }

    #[test]
    fn every_earlier_command_is_still_offered() {
        for c in contexts() {
            let ids: Vec<usize> = all(&context_model(&c)).iter().map(|i| i.id).collect();
            for id in [M_NEW, M_REFRESH, M_MORE] {
                assert!(ids.contains(&id), "{id}");
            }
            if c.has_sel {
                for id in [M_OPEN, M_COPY, M_CUT, M_RENAME, M_DELETE_FOREVER] {
                    assert!(ids.contains(&id), "{id}");
                }
                assert_eq!(ids.contains(&M_OPEN_TAB), c.sel_is_dir);
                assert_eq!(ids.contains(&M_PASTE), c.can_paste);
                assert_eq!(ids.contains(&M_DELETE), !c.shift);
            } else {
                assert!(ids.contains(&M_PASTE));
            }
        }
    }

    #[test]
    fn access_keys_are_unique_and_appear_in_their_label() {
        for c in contexts() {
            let m = context_model(&c);
            let mut levels = vec![m
                .actions
                .iter()
                .chain(&m.items)
                .cloned()
                .collect::<Vec<_>>()];
            for i in &m.items {
                if !i.submenu.is_empty() {
                    levels.push(i.submenu.clone());
                }
            }
            for level in levels {
                let mut seen = HashSet::new();
                for i in level.iter().filter(|i| !i.separator) {
                    assert!(seen.insert(i.key), "{} reuses {}", i.label, i.key);
                    assert!(
                        i.label.to_ascii_uppercase().contains(i.key),
                        "{} lacks {}",
                        i.label,
                        i.key
                    );
                }
            }
        }
    }

    #[test]
    fn home_background_offers_only_what_works_there() {
        let m = context_model(&MenuCtx {
            on_home: true,
            ..MenuCtx::default()
        });
        assert_eq!(all(&m).len(), 1);
    }
}
