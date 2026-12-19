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

mod win32;

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use lyfe_storage::engine::StorageEngine;
use lyfe_storage::explorer::{date_group, DateGroup, ExplorerStorage};
use lyfe_storage::model::Metric;
use lyfe_storage::treemap::{squarify, Rect};
use win32::*;

const PAPER: u32 = rgb(0xF5, 0xF5, 0xF2);
const INK: u32 = rgb(0x17, 0x17, 0x1B);
const COBALT: u32 = rgb(0x18, 0x45, 0xF5);
const SKY: u32 = rgb(0xA6, 0xC9, 0xF5);
const LILAC: u32 = rgb(0xC4, 0xB5, 0xED);
const WHITE: u32 = rgb(0xFF, 0xFF, 0xFF);
const MUTED: u32 = rgb(0x6B, 0x6B, 0x72);
const DANGER: u32 = rgb(0xB3, 0x2D, 0x2D);
const ROW_H: i32 = 21;
const TAB_H: i32 = 30;
const BAR_H: i32 = 38;
const STATUS_H: i32 = 24;
const PREVIEW_W: i32 = 300;
const SIDEBAR_W: i32 = 180;
const WM_CLOSE: u32 = 0x0010;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ViewMode {
    Details,
    Treemap,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SortKey {
    Name,
    Size,
    Date,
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
    Go,
    ToggleView,
    ToggleDual,
    TogglePreview,
    ToggleGroup,
    ToggleTheme,
    Sort(usize, SortKey),
    Bookmark(usize),
    AddBookmark,
    Crumb(usize, PathBuf),
    NewFolder,
    Delete,
    Copy,
    Move,
    Row(usize, usize),
    Group(usize, DateGroup),
    TreeCell(usize, usize),
}

struct Hit {
    rect: RECT,
    action: Action,
}

struct Button {
    rect: RECT,
    action: Action,
    label: String,
}

struct Fonts {
    body: HFONT,
    small: HFONT,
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
}

/// A modal/shell action that must run outside the App lock (they pump Windows
/// messages and would otherwise re-enter the locked WndProc).
enum PendingOp {
    Delete(Vec<PathBuf>),
    Copy(Vec<PathBuf>, PathBuf),
    Move(Vec<PathBuf>, PathBuf),
}

impl PendingOp {
    fn describe(&self) -> String {
        match self {
            PendingOp::Delete(v) => format!("Send {} item(s) to the Recycle Bin?", v.len()),
            PendingOp::Copy(v, d) => format!("Copy {} item(s) to '{}'?", v.len(), d.display()),
            PendingOp::Move(v, d) => format!("Move {} item(s) to '{}'?", v.len(), d.display()),
        }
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
        for name in ["Desktop", "Downloads", "Documents", "Pictures"] {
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
    collapsed: HashSet<DateGroup>,
    engine: Option<ExplorerStorage>,
    sizes_cached: bool,
    status: String,
    client: RECT,
    edit_rect: RECT,
    filter_rect: RECT,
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
    syncing_edits: bool,
    pending: Option<PendingOp>,
    state_path: PathBuf,
    bookmarks: Vec<PathBuf>,
    folder_prefs: HashMap<PathBuf, ViewPrefs>,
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
    let d = t.duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    (d.as_secs() as i64 + 11_644_473_600) * 10_000_000 + d.subsec_nanos() as i64 / 100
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
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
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
    let preview_w = if preview { PREVIEW_W } else { 0 };
    let area = RECT::new(
        SIDEBAR_W,
        TAB_H + BAR_H,
        client.w() - SIDEBAR_W,
        client.h() - TAB_H - BAR_H - STATUS_H,
    );
    let width = if dual {
        (area.w() - preview_w) / 2
    } else {
        area.w() - preview_w
    };
    [
        RECT::new(area.left, area.top, width.max(0), area.h()),
        RECT::new(
            area.left + if dual { width } else { 0 },
            area.top,
            if dual { width.max(0) } else { 0 },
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
        entries.push(Entry {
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

// ---------------------------------------------------------------------------
// GDI helpers
// ---------------------------------------------------------------------------

struct Gdi {
    hdc: HDC,
    dark: bool,
    brushes: Vec<(u32, HBRUSH)>,
}

impl Gdi {
    fn new(hdc: HDC, dark: bool) -> Gdi {
        Gdi {
            hdc,
            dark,
            brushes: Vec::new(),
        }
    }
    fn map(&self, color: u32) -> u32 {
        if self.dark {
            invert_lightness(color)
        } else {
            color
        }
    }
    fn brush(&mut self, color: u32) -> HBRUSH {
        let color = self.map(color);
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
        let color = self.map(color);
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
}

/// Hue-preserving lightness inversion used for the dark theme. Applied at the
/// GDI boundary so every existing colour (including mixes) maps coherently.
fn invert_lightness(color: u32) -> u32 {
    let r = (color & 0xFF) as f32 / 255.0;
    let g = ((color >> 8) & 0xFF) as f32 / 255.0;
    let b = ((color >> 16) & 0xFF) as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d < f32::EPSILON {
        let v = (1.0 - l) * 255.0;
        let v = v.clamp(0.0, 255.0) as u8;
        return rgb(v, v, v);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    let l = 1.0 - l;
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let h = h / 6.0;
    let hue = |t: f32| -> f32 {
        let t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    let to = |v: f32| (v * 255.0).clamp(0.0, 255.0) as u8;
    rgb(to(hue(h + 1.0 / 3.0)), to(hue(h)), to(hue(h - 1.0 / 3.0)))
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

fn text_fmt() -> u32 {
    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX
}

/// Name / size / date columns for a details row, non-overlapping at any width.
fn columns(r: RECT) -> [RECT; 3] {
    let avail = (r.w() - 12).max(0);
    let date_w = (avail / 3).min(150);
    let size_w = (avail / 4).min(110);
    let name_w = (avail - date_w - size_w).max(0);
    [
        RECT::new(r.left + 6, r.top, name_w, r.h()),
        RECT::new(r.left + 6 + name_w, r.top, size_w, r.h()),
        RECT::new(r.right - 6 - date_w, r.top, date_w, r.h()),
    ]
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
            preview: true,
            dark: false,
            collapsed: HashSet::new(),
            engine,
            sizes_cached,
            status: if sizes_cached {
                "Cached folder sizes loaded".to_string()
            } else {
                "No storage snapshot: folder sizes shown as -".to_string()
            },
            client: RECT::default(),
            edit_rect: RECT::default(),
            filter_rect: RECT::default(),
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
            syncing_edits: false,
            pending: None,
            state_path: state_path(),
            bookmarks: {
                let s = load_saved_state(&state_path());
                if s.bookmarks.is_empty() {
                    default_bookmarks()
                } else {
                    s.bookmarks
                }
            },
            folder_prefs: load_saved_state(&state_path()).prefs,
        };
        let saved = load_saved_state(&app.state_path);
        if restore_session && !saved.tabs.is_empty() {
            for t in &saved.tabs {
                let left = if t.left.is_dir() {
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
                app.tabs.push(Tab {
                    panes: [Pane::new(left), Pane::new(right)],
                    active: t.active.min(1),
                    dual: t.dual,
                });
            }
            app.active_tab = saved.active_tab.min(app.tabs.len() - 1);
        } else {
            let right = start
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| start.clone());
            app.tabs.push(Tab {
                panes: [Pane::new(start), Pane::new(right)],
                active: 0,
                dual: true,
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
        app
    }

    fn save_state(&self) {
        let s = SavedState {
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
        };
        let _ = save_saved_state(&self.state_path, &s);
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
            std::thread::spawn(move || {
                let (text, binary) = read_preview(&path);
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
            }
        }
    }

    fn sync_filter(&mut self) {
        let text = wide(&self.active_pane().filter);
        self.syncing_edits = true;
        unsafe {
            SetWindowTextW(self.filter_edit, text.as_ptr());
        }
        self.syncing_edits = false;
    }

    fn update_filter(&mut self) {
        if self.syncing_edits {
            return;
        }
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
        if !path.is_dir() {
            self.status = format!("Not a folder: {}", path.display());
            return;
        }
        let prefs = self.folder_prefs.get(&path).copied();
        let p = &mut self.tabs[tab].panes[pane];
        if p.path == path {
            return;
        }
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
        let text = wide(&short_path(&self.active_pane().path));
        unsafe {
            SetWindowTextW(self.edit, text.as_ptr());
        }
    }

    fn address_go(&mut self) {
        let mut buf = [0u16; 1024];
        let n = unsafe { GetWindowTextW(self.edit, buf.as_mut_ptr(), buf.len() as i32) };
        let s = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        let path = PathBuf::from(s.trim());
        let tab = self.active_tab;
        let pane = self.tab().active;
        self.navigate(tab, pane, path);
        unsafe { SetFocus(self.hwnd) };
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
            dual: true,
        });
        self.active_tab = self.tabs.len() - 1;
        self.load_pane(self.active_tab, 0);
        self.load_pane(self.active_tab, 1);
        self.sync_address();
        self.relayout(self.client.w(), self.client.h());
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

    fn new_folder(&mut self) {
        let dir = self.active_pane().path.clone();
        let mut p = dir.join("New folder");
        let mut n = 2;
        while p.exists() {
            p = dir.join(format!("New folder ({n})"));
            n += 1;
        }
        let w = wide(&p.to_string_lossy());
        let ok = unsafe { CreateDirectoryW(w.as_ptr(), std::ptr::null_mut()) } != 0;
        self.status = if ok {
            format!("Created {}", p.display())
        } else {
            format!("Could not create {}", p.display())
        };
        self.reload_all();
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

    /// Queues a Recycle Bin operation. The confirmation and shell call run in
    /// the message loop, outside the App lock (they pump messages).
    fn delete_selected(&mut self) {
        let paths = self.selected_paths();
        if paths.is_empty() {
            return;
        }
        self.pending = Some(PendingOp::Delete(paths));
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
                    // L: focus the address bar
                    unsafe {
                        SetFocus(self.edit);
                        SendMessageW(self.edit, EM_SETSEL, 0, -1);
                    }
                }
                0x46 => {
                    // F: focus the filter
                    unsafe {
                        SetFocus(self.filter_edit);
                        SendMessageW(self.filter_edit, EM_SETSEL, 0, -1);
                    }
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
                let rows =
                    ((self.client.h() - TAB_H - BAR_H - STATUS_H - 70) / ROW_H).max(1) as usize;
                let p = self.active_pane_mut();
                let len = p.entries.len();
                p.sel.move_by(delta, extend, len);
                if let Some(f) = p.sel.focused() {
                    if f < p.scroll {
                        p.scroll = f;
                    } else if f >= p.scroll + rows {
                        p.scroll = f + 1 - rows;
                    }
                }
                self.request_preview();
            }
            VK_RETURN => {
                if let Some(e) = self.selected_entry() {
                    if e.is_dir {
                        let tab = self.active_tab;
                        let pane = self.tab().active;
                        self.navigate(tab, pane, e.path);
                    }
                }
            }
            VK_ESCAPE => unsafe {
                SetFocus(self.hwnd);
            },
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

    // -- layout -----------------------------------------------------------

    fn relayout(&mut self, w: i32, h: i32) {
        let w = w.max(600);
        let h = h.max(400);
        self.client = RECT::new(0, 0, w, h);
        let dual = self.tab().dual;
        let view = self.active_pane().prefs.view;
        let grouped = self.active_pane().prefs.group;
        let mut buttons: Vec<Button> = Vec::new();
        let mut x = 8;
        let mut push = |action: Action, label: &str, width: i32, buttons: &mut Vec<Button>| {
            buttons.push(Button {
                rect: RECT::new(x, TAB_H + 7, width, 24),
                action,
                label: label.to_string(),
            });
            x += width + 4;
        };
        push(Action::Back, "<", 30, &mut buttons);
        push(Action::Forward, ">", 30, &mut buttons);
        push(Action::Up, "^", 30, &mut buttons);
        let edit_x = x + 4;
        let right_start = w
            - 8
            - (44 + 4 + 74 + 4 + 58 + 4 + 64 + 4 + 60 + 4 + 54 + 4 + 48 + 4 + 56 + 4 + 56 + 4 + 50);
        let filter_w = 170;
        let edit_w = (right_start - edit_x - 46 - filter_w - 4).max(120);
        let mut rx = right_start;
        let mut push_right =
            |action: Action, label: &str, width: i32, buttons: &mut Vec<Button>| {
                buttons.push(Button {
                    rect: RECT::new(rx, TAB_H + 7, width, 24),
                    action,
                    label: label.to_string(),
                });
                rx += width + 4;
            };
        push_right(Action::Go, "Go", 44, &mut buttons);
        push_right(
            Action::ToggleView,
            if view == ViewMode::Details {
                "Treemap"
            } else {
                "List"
            },
            74,
            &mut buttons,
        );
        push_right(
            Action::ToggleDual,
            if dual { "Single" } else { "Dual" },
            58,
            &mut buttons,
        );
        push_right(Action::TogglePreview, "Preview", 64, &mut buttons);
        push_right(
            Action::ToggleGroup,
            if grouped { "Ungroup" } else { "Group" },
            60,
            &mut buttons,
        );
        push_right(Action::NewFolder, "New", 54, &mut buttons);
        push_right(Action::Delete, "Delete", 48, &mut buttons);
        push_right(Action::Copy, "Copy", 56, &mut buttons);
        push_right(Action::Move, "Move", 56, &mut buttons);
        push_right(
            Action::ToggleTheme,
            if self.dark { "Light" } else { "Dark" },
            50,
            &mut buttons,
        );
        self.buttons = buttons;
        self.edit_rect = RECT::new(edit_x, TAB_H + 9, edit_w, 22);
        self.filter_rect = RECT::new(edit_x + edit_w + 4, TAB_H + 9, filter_w, 22);
        unsafe {
            MoveWindow(
                self.edit,
                self.edit_rect.left,
                self.edit_rect.top,
                self.edit_rect.w(),
                self.edit_rect.h(),
                1,
            );
            MoveWindow(
                self.filter_edit,
                self.filter_rect.left,
                self.filter_rect.top,
                self.filter_rect.w(),
                self.filter_rect.h(),
                1,
            );
        }
        let mut tabs = Vec::new();
        let mut tx = 8;
        for i in 0..self.tabs.len() {
            let title = self.tabs[i].panes[self.tabs[i].active]
                .path
                .display()
                .to_string();
            tabs.push(Button {
                rect: RECT::new(tx, 4, 150, TAB_H - 8),
                action: Action::Tab(i),
                label: title,
            });
            tx += 154;
        }
        tabs.push(Button {
            rect: RECT::new(tx, 4, 30, TAB_H - 8),
            action: Action::NewTab,
            label: "+".to_string(),
        });
        self.tab_hits = tabs;
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
    }

    // -- painting ---------------------------------------------------------

    fn paint(&mut self, hdc: HDC) {
        let w = self.client.w().max(1);
        let h = self.client.h().max(1);
        let mem = unsafe { CreateCompatibleDC(hdc) };
        let bmp = unsafe { CreateCompatibleBitmap(hdc, w, h) };
        let old = unsafe { SelectObject(mem, bmp) };
        let mut hits: Vec<Hit> = Vec::new();
        {
            let mut g = Gdi::new(mem, self.dark);
            self.draw(&mut g, &mut hits);
        }
        unsafe {
            BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteObject(bmp);
            DeleteDC(mem);
        }
        self.hits = hits;
    }

    fn draw(&mut self, g: &mut Gdi, hits: &mut Vec<Hit>) {
        let fonts = &self.fonts;
        let client = self.client;
        g.fill(client, PAPER);
        // tabs
        g.fill(RECT::new(0, 0, client.w(), TAB_H), mix(PAPER, LILAC, 0.25));
        for (i, b) in self.tab_hits.iter().enumerate() {
            let active = matches!(b.action, Action::Tab(t) if t == self.active_tab);
            g.fill(b.rect, if active { PAPER } else { mix(PAPER, SKY, 0.25) });
            g.frame(b.rect, if active { COBALT } else { mix(INK, PAPER, 0.6) });
            g.text(b.rect.inset(4), &b.label, fonts.small, INK, text_fmt());
            hits.push(Hit {
                rect: b.rect,
                action: b.action.clone(),
            });
            let _ = i;
        }
        // toolbar
        g.fill(RECT::new(0, TAB_H, client.w(), BAR_H), PAPER);
        g.fill(
            RECT::new(0, TAB_H + BAR_H - 1, client.w(), 1),
            mix(INK, PAPER, 0.7),
        );
        for b in &self.buttons {
            let disabled = matches!(b.action, Action::Back | Action::Forward) && false;
            g.fill(
                b.rect,
                if matches!(b.action, Action::Delete) {
                    mix(DANGER, PAPER, 0.85)
                } else {
                    mix(PAPER, SKY, 0.12)
                },
            );
            g.frame(b.rect, if disabled { mix(INK, PAPER, 0.7) } else { INK });
            g.text(
                b.rect,
                &b.label,
                fonts.small,
                if matches!(b.action, Action::Delete) {
                    DANGER
                } else {
                    INK
                },
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            hits.push(Hit {
                rect: b.rect,
                action: b.action.clone(),
            });
        }
        if self.edit == 0 {
            // Headless render: stand in for the child EDIT control.
            g.fill(self.edit_rect, WHITE);
            g.frame(self.edit_rect, mix(INK, PAPER, 0.5));
            let path = short_path(&self.active_pane().path);
            g.text(self.edit_rect.inset(4), &path, fonts.small, INK, text_fmt());
        }
        if self.filter_edit == 0 {
            g.fill(self.filter_rect, WHITE);
            g.frame(self.filter_rect, mix(INK, PAPER, 0.5));
            g.text(
                self.filter_rect.inset(4),
                "Filter",
                fonts.small,
                MUTED,
                text_fmt(),
            );
        }
        // panes
        let dual = self.tab().dual;
        let count = if dual { 2 } else { 1 };
        self.draw_sidebar(g, hits);
        for p in 0..count {
            let r = self.pane_rect(p);
            self.draw_pane(g, p, r, hits);
        }
        if self.preview {
            let r = RECT::new(
                client.w() - PREVIEW_W,
                TAB_H + BAR_H,
                PREVIEW_W,
                client.h() - TAB_H - BAR_H - STATUS_H,
            );
            self.draw_preview(g, r);
        }
        // status
        let sr = RECT::new(0, client.h() - STATUS_H, client.w(), STATUS_H);
        g.fill(sr, COBALT);
        let active = self.tab().active;
        let path = short_path(&self.active_pane().path);
        let counts = {
            let p = self.active_pane();
            format!("{} items", p.entries.len())
        };
        let cache = if self.sizes_cached {
            "sizes: cached"
        } else {
            "sizes: -"
        };
        let left = format!("{path}   ·   {counts}   ·   {cache}   ·   {}", self.status);
        g.text(sr.inset(8), &left, fonts.small, PAPER, text_fmt());
        let mode = format!(
            "{} · pane {}",
            if self.active_pane().prefs.view == ViewMode::Details {
                "Details"
            } else {
                "Treemap"
            },
            active + 1
        );
        g.text(
            sr.inset(8),
            &mode,
            fonts.small,
            PAPER,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
    }

    fn draw_pane(&self, g: &mut Gdi, pane_idx: usize, rect: RECT, hits: &mut Vec<Hit>) {
        let pane = &self.tab().panes[pane_idx];
        let active = self.tab().active == pane_idx;
        g.fill(
            rect,
            if active {
                mix(PAPER, SKY, 0.10)
            } else {
                mix(PAPER, LILAC, 0.08)
            },
        );
        g.frame(rect, if active { COBALT } else { mix(INK, PAPER, 0.6) });
        let header = RECT::new(rect.left, rect.top, rect.w(), 24);
        g.fill(
            header,
            if active {
                mix(SKY, PAPER, 0.4)
            } else {
                mix(PAPER, LILAC, 0.2)
            },
        );
        // Breadcrumbs: clickable segments, dropping leading ones when narrow.
        let segs = crumbs(&pane.path);
        let sep_w = g.text_width(" › ", self.fonts.small);
        let avail = header.w() - 12;
        let widths: Vec<i32> = segs
            .iter()
            .map(|(s, _)| g.text_width(s, self.fonts.small).min(180))
            .collect();
        let mut total: i32 = widths.iter().sum::<i32>() + sep_w * (segs.len() as i32 - 1).max(0);
        let mut start = 0usize;
        while total > avail && start + 1 < segs.len() {
            total -= widths[start] + sep_w;
            start += 1;
        }
        let mut x = header.left + 6;
        if start > 0 {
            let w = g.text_width("…", self.fonts.small);
            g.text(
                RECT::new(x, header.top, w + 4, header.h()),
                "…",
                self.fonts.small,
                MUTED,
                text_fmt(),
            );
            x += w + sep_w;
        }
        for i in start..segs.len() {
            let (label, path) = &segs[i];
            let w = widths[i];
            let r = RECT::new(x, header.top, w, header.h());
            g.text(r, label, self.fonts.small, INK, text_fmt());
            hits.push(Hit {
                rect: r,
                action: Action::Crumb(pane_idx, path.clone()),
            });
            x += w;
            if i + 1 < segs.len() {
                g.text(
                    RECT::new(x, header.top, sep_w, header.h()),
                    "›",
                    self.fonts.small,
                    MUTED,
                    text_fmt(),
                );
                x += sep_w;
            }
        }
        let content = RECT::new(rect.left + 1, rect.top + 25, rect.w() - 2, rect.h() - 26);
        match pane.prefs.view {
            ViewMode::Details => self.draw_details(g, pane_idx, pane, content, hits),
            ViewMode::Treemap => self.draw_treemap(g, pane_idx, pane, content, hits),
        }
    }

    fn draw_details(
        &self,
        g: &mut Gdi,
        pane_idx: usize,
        pane: &Pane,
        rect: RECT,
        hits: &mut Vec<Hit>,
    ) {
        let cols = RECT::new(rect.left, rect.top, rect.w(), 19);
        g.fill(cols, mix(PAPER, INK, 0.08));
        let [name_r, size_r, date_r] = columns(cols);
        let arrow = |k: SortKey| {
            if pane.prefs.sort == k {
                if pane.prefs.asc {
                    " ▲"
                } else {
                    " ▼"
                }
            } else {
                ""
            }
        };
        g.text(
            name_r,
            &format!("Name{}", arrow(SortKey::Name)),
            self.fonts.small,
            MUTED,
            text_fmt(),
        );
        g.text(
            size_r,
            &format!("Size{}", arrow(SortKey::Size)),
            self.fonts.small,
            MUTED,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        g.text(
            date_r,
            &format!("Modified{}", arrow(SortKey::Date)),
            self.fonts.small,
            MUTED,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        hits.push(Hit {
            rect: name_r,
            action: Action::Sort(pane_idx, SortKey::Name),
        });
        hits.push(Hit {
            rect: size_r,
            action: Action::Sort(pane_idx, SortKey::Size),
        });
        hits.push(Hit {
            rect: date_r,
            action: Action::Sort(pane_idx, SortKey::Date),
        });
        let list = RECT::new(rect.left, cols.bottom, rect.w(), rect.bottom - cols.bottom);
        // Flat display rows: group headers plus entries.
        enum Row {
            Group(DateGroup, usize),
            Entry(usize),
        }
        let mut rows: Vec<Row> = Vec::new();
        if pane.prefs.group {
            for (group, start, len) in &pane.groups {
                rows.push(Row::Group(*group, *len));
                if !self.collapsed.contains(group) {
                    for i in *start..*start + *len {
                        rows.push(Row::Entry(i));
                    }
                }
            }
        } else {
            for i in 0..pane.entries.len() {
                rows.push(Row::Entry(i));
            }
        }
        if pane.loading && pane.entries.is_empty() {
            g.text(
                list.inset(10),
                "Loading…",
                self.fonts.body,
                MUTED,
                text_fmt(),
            );
            return;
        }
        let max_rows = (list.h() / ROW_H).max(0) as usize;
        let scroll = pane.scroll.min(rows.len().saturating_sub(1));
        let mut y = list.top;
        for (k, row) in rows.iter().enumerate().skip(scroll).take(max_rows) {
            let r = RECT::new(list.left, y, list.w(), ROW_H);
            match row {
                Row::Group(group, len) => {
                    g.fill(r, mix(SKY, PAPER, 0.55));
                    let arrow = if self.collapsed.contains(group) {
                        ">"
                    } else {
                        "v"
                    };
                    g.text(
                        r.inset(4),
                        &format!("{arrow}  {}  ({len})", group.label()),
                        self.fonts.small,
                        INK,
                        text_fmt(),
                    );
                    hits.push(Hit {
                        rect: r,
                        action: Action::Group(pane_idx, *group),
                    });
                }
                Row::Entry(i) => {
                    let Some(e) = pane.entries.get(*i) else {
                        continue;
                    };
                    if pane.sel.is_selected(*i) {
                        g.fill(r, SKY);
                    } else if k % 2 == 0 {
                        g.fill(r, mix(PAPER, WHITE, 0.4));
                    }
                    let name = if e.is_dir {
                        format!("{}\\", e.name)
                    } else {
                        e.name.clone()
                    };
                    let size = if e.is_dir {
                        e.allocated.map(fmt_size).unwrap_or_else(|| "-".to_string())
                    } else {
                        fmt_size(e.allocated.unwrap_or(e.size))
                    };
                    let [name_r, size_r, date_r] = columns(r);
                    g.text(
                        name_r,
                        &name,
                        self.fonts.body,
                        if e.is_dir { COBALT } else { INK },
                        text_fmt(),
                    );
                    g.text(
                        size_r,
                        &size,
                        self.fonts.small,
                        MUTED,
                        DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                    g.text(
                        date_r,
                        &format_date(e.modified_local),
                        self.fonts.small,
                        MUTED,
                        DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                    hits.push(Hit {
                        rect: r,
                        action: Action::Row(pane_idx, *i),
                    });
                }
            }
            y += ROW_H;
        }
    }

    fn draw_treemap(
        &self,
        g: &mut Gdi,
        pane_idx: usize,
        pane: &Pane,
        rect: RECT,
        hits: &mut Vec<Hit>,
    ) {
        if pane.entries.is_empty() {
            g.text(
                rect.inset(20),
                "Empty folder",
                self.fonts.title,
                MUTED,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            return;
        }
        let weights: Vec<u64> = pane
            .entries
            .iter()
            .map(|e| e.allocated.unwrap_or(e.size).max(1))
            .collect();
        let rects = squarify(
            &weights,
            Rect::new(
                rect.left as f32 + 2.0,
                rect.top as f32 + 2.0,
                rect.w() as f32 - 4.0,
                rect.h() as f32 - 4.0,
            ),
        );
        for (i, (e, rr)) in pane.entries.iter().zip(rects).enumerate() {
            if rr.w < 2.0 || rr.h < 2.0 {
                continue;
            }
            let r = RECT::new(
                rr.x.round() as i32,
                rr.y.round() as i32,
                rr.w.round() as i32,
                rr.h.round() as i32,
            );
            let base = if e.is_dir {
                SKY
            } else {
                if i % 3 == 0 {
                    LILAC
                } else if i % 3 == 1 {
                    SKY
                } else {
                    COBALT
                }
            };
            g.fill(r, mix(base, PAPER, 0.45));
            g.frame(r, mix(INK, PAPER, 0.5));
            if r.w() > 50 && r.h() > 18 {
                g.text(
                    r.inset(3),
                    &e.name,
                    self.fonts.small,
                    INK,
                    DT_LEFT | DT_TOP | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                );
            }
            if r.w() > 50 && r.h() > 34 {
                let s = fmt_size(e.allocated.unwrap_or(e.size));
                g.text(
                    RECT::new(r.left + 3, r.top + 16, r.w() - 6, 16),
                    &s,
                    self.fonts.small,
                    MUTED,
                    DT_LEFT | DT_TOP | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                );
            }
            if pane.sel.is_selected(i) {
                g.frame(r, COBALT);
                g.frame(r.inset(1), COBALT);
            }
            hits.push(Hit {
                rect: r,
                action: Action::TreeCell(pane_idx, i),
            });
        }
    }

    fn draw_sidebar(&self, g: &mut Gdi, hits: &mut Vec<Hit>) {
        let r = RECT::new(
            0,
            TAB_H + BAR_H,
            SIDEBAR_W,
            self.client.h() - TAB_H - BAR_H - STATUS_H,
        );
        g.fill(r, mix(PAPER, LILAC, 0.18));
        g.fill(
            RECT::new(r.right - 1, r.top, 1, r.h()),
            mix(INK, PAPER, 0.7),
        );
        g.text(
            RECT::new(r.left + 8, r.top + 6, r.w() - 16, 20),
            "Places",
            self.fonts.title,
            INK,
            text_fmt(),
        );
        let active = self.active_pane().path.clone();
        let mut y = r.top + 30;
        for (i, p) in self.bookmarks.iter().enumerate() {
            if y + 24 > r.bottom - 34 {
                break;
            }
            let row = RECT::new(r.left + 6, y, r.w() - 12, 22);
            if *p == active {
                g.fill(row, SKY);
            }
            let label = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.display().to_string());
            g.text(row.inset(4), &label, self.fonts.small, INK, text_fmt());
            hits.push(Hit {
                rect: row,
                action: Action::Bookmark(i),
            });
            y += 24;
        }
        let add = RECT::new(r.left + 6, r.bottom - 28, r.w() - 12, 22);
        g.fill(add, mix(SKY, PAPER, 0.5));
        g.text(
            add,
            "+ Add current",
            self.fonts.small,
            INK,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        hits.push(Hit {
            rect: add,
            action: Action::AddBookmark,
        });
    }

    fn draw_preview(&self, g: &mut Gdi, rect: RECT) {
        g.fill(rect, mix(PAPER, LILAC, 0.10));
        g.fill(
            RECT::new(rect.left, rect.top, 1, rect.h()),
            mix(INK, PAPER, 0.65),
        );
        let inner = rect.inset(10);
        g.text(
            RECT::new(inner.left, inner.top, inner.w(), 22),
            "Preview",
            self.fonts.title,
            INK,
            text_fmt(),
        );
        let body = RECT::new(inner.left, inner.top + 28, inner.w(), inner.h() - 28);
        let Some(_e) = self.selected_entry() else {
            let cat = "  /\\_/\\\n ( o.o )\n  > ^ <\n\n  select a file";
            g.text(
                body,
                cat,
                self.fonts.mono,
                MUTED,
                DT_LEFT | DT_TOP | DT_NOPREFIX,
            );
            return;
        };
        if self.preview_binary {
            g.text(
                body,
                &self.preview_text,
                self.fonts.body,
                INK,
                DT_LEFT | DT_TOP | DT_WORDBREAK | DT_NOPREFIX,
            );
        } else {
            g.text(
                body,
                &self.preview_text,
                self.fonts.mono,
                INK,
                DT_LEFT | DT_TOP | DT_NOPREFIX,
            );
        }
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
        match action {
            Action::Tab(i) => {
                if i < self.tabs.len() {
                    self.active_tab = i;
                    self.sync_address();
                    self.relayout(self.client.w(), self.client.h());
                }
            }
            Action::NewTab => self.new_tab(),
            Action::Back => self.go_history(true),
            Action::Forward => self.go_history(false),
            Action::Up => self.go_up(),
            Action::Go => self.address_go(),
            Action::ToggleView => {
                let p = self.active_pane_mut();
                p.prefs.view = if p.prefs.view == ViewMode::Details {
                    ViewMode::Treemap
                } else {
                    ViewMode::Details
                };
                self.remember_prefs();
                self.relayout(self.client.w(), self.client.h());
            }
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
            Action::ToggleGroup => {
                let (tab, pane) = (self.active_tab, self.tab().active);
                let p = &mut self.tabs[tab].panes[pane];
                p.prefs.group = !p.prefs.group;
                self.apply_view(tab, pane);
                self.remember_prefs();
                self.relayout(self.client.w(), self.client.h());
            }
            Action::ToggleTheme => {
                self.dark = !self.dark;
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
            Action::Copy => self.transfer(true),
            Action::Move => self.transfer(false),
            Action::Crumb(p, path) => {
                self.tabs[self.active_tab].active = p;
                self.navigate(self.active_tab, p, path);
            }
            Action::Bookmark(i) => {
                if let Some(path) = self.bookmarks.get(i).cloned() {
                    let tab = self.active_tab;
                    let pane = self.tab().active;
                    self.navigate(tab, pane, path);
                }
            }
            Action::AddBookmark => {
                let p = self.active_pane().path.clone();
                if !self.bookmarks.contains(&p) {
                    self.bookmarks.push(p);
                }
                self.save_state();
            }
            Action::Row(p, i) => {
                if p >= self.tab().panes.len()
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
                    if let Some(e) = target {
                        if e.is_dir {
                            self.navigate(self.active_tab, p, e.path);
                        }
                    }
                }
                self.sync_address();
                self.request_preview();
                unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
            }
            Action::Group(p, group) => {
                if p >= self.tab().panes.len() {
                    return;
                }
                self.tab_mut().active = p;
                if !self.collapsed.remove(&group) {
                    self.collapsed.insert(group);
                }
                unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
            }
            Action::TreeCell(p, i) => {
                if p >= self.tab().panes.len()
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
                    if let Some(e) = target {
                        if e.is_dir {
                            self.navigate(self.active_tab, p, e.path);
                        }
                    }
                }
                self.sync_address();
                self.request_preview();
                unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
            }
        }
    }
}

fn render_to_bmp(app: &mut App, path: &Path, w: i32, h: i32) -> std::io::Result<()> {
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
            let dark = app.dark;
            let mut g = Gdi::new(mem, dark);
            let mut hits = Vec::new();
            app.draw(&mut g, &mut hits);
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

fn confirm(hwnd: HWND, text: &str) -> bool {
    let m = wide(text);
    let c = wide("Explorer");
    (unsafe { MessageBoxW(hwnd, m.as_ptr(), c.as_ptr(), MB_YESNO | MB_ICONWARNING) }) == IDYES
}

fn shell_op_ui(hwnd: HWND, op: &PendingOp) -> (i32, bool) {
    let (func, paths, to, flags) = match op {
        PendingOp::Delete(v) => (
            FO_DELETE,
            v.as_slice(),
            None,
            FOF_ALLOWUNDO | FOF_WANTNUKEWARNING,
        ),
        PendingOp::Copy(v, d) => (FO_COPY, v.as_slice(), Some(d.as_path()), FOF_ALLOWUNDO),
        PendingOp::Move(v, d) => (FO_MOVE, v.as_slice(), Some(d.as_path()), FOF_ALLOWUNDO),
    };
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
fn run_pending(hwnd: HWND) {
    if OP_BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    loop {
        let op = {
            let Some(app) = APP.get() else { break };
            let mut a = app.lock().unwrap();
            a.pending.take()
        };
        let Some(op) = op else { break };
        let desc = op.describe();
        if !confirm(hwnd, &desc) {
            set_status_and_reload(hwnd, "Operation cancelled".to_string());
            continue;
        }
        if let PendingOp::Copy(paths, d) | PendingOp::Move(paths, d) = &op {
            let collisions = paths
                .iter()
                .filter(|p| p.file_name().map(|n| d.join(n).exists()).unwrap_or(false))
                .count();
            if collisions > 0
                && !confirm(
                    hwnd,
                    &format!(
                        "{collisions} item(s) already exist in the destination. Windows will ask about replacements. Continue?"
                    ),
                )
            {
                set_status_and_reload(hwnd, "Operation cancelled".to_string());
                continue;
            }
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

fn make_fonts() -> Fonts {
    let face = wide("Segoe UI");
    let mono = wide("Consolas");
    unsafe {
        Fonts {
            body: CreateFontW(
                -16,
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
                -14,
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
                -20,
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
                -15,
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

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_DESTROY => {
            if let Some(app) = APP.get() {
                let mut a = app.lock().unwrap();
                for t in &mut a.tabs {
                    for p in &mut t.panes {
                        p.cancel.store(true, Ordering::Relaxed);
                    }
                }
                a.save_state();
            }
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
                let mut a = app.lock().unwrap();
                a.drain_async();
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
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut start = PathBuf::from(r"C:\Program Files");
    let mut minimized = false;
    let mut exit_after: Option<u64> = None;
    let mut render: Option<PathBuf> = None;
    let mut treemap = false;
    let mut no_session = false;
    let mut dark = false;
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
            "--dark" => {
                dark = true;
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
    if let Some(out) = render {
        let mut app = App::new(0, 0, 0, start, true, false);
        app.dark = dark;
        if treemap {
            app.tabs[0].panes[0].prefs.view = ViewMode::Treemap;
        }
        app.relayout(1440, 900);
        match render_to_bmp(&mut app, &out, 1440, 900) {
            Ok(()) => println!("rendered {}", out.display()),
            Err(e) => eprintln!("render failed: {e}"),
        }
        return;
    }
    unsafe {
        let _ = CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED);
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
        let edit = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            wide("EDIT").as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL,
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
            WS_EX_CLIENTEDGE,
            wide("EDIT").as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL,
            10,
            10,
            150,
            22,
            hwnd,
            FILTER_ID as HMENU,
            instance,
            std::ptr::null_mut(),
        );
        let mut app = App::new(hwnd, edit, filter_edit, start, false, !no_session);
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
        assert_eq!(dual[0].w(), (1440 - SIDEBAR_W - 300) / 2);
        assert_eq!(dual[0].right, dual[1].left);
        assert_eq!(dual[1].w(), (1440 - SIDEBAR_W - 300) / 2);
        let single = pane_rects(client, false, false);
        assert_eq!(single[0].w(), 1440 - SIDEBAR_W);
        assert_eq!(single[1].w(), 0);
        let no_preview = pane_rects(client, true, false);
        assert_eq!(no_preview[0].w(), (1440 - SIDEBAR_W) / 2);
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

    fn luma(c: u32) -> f32 {
        let r = (c & 0xFF) as f32;
        let g = ((c >> 8) & 0xFF) as f32;
        let b = ((c >> 16) & 0xFF) as f32;
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    #[test]
    fn lightness_inversion_is_reversible_and_flips_contrast() {
        for c in [PAPER, INK, SKY, COBALT, LILAC, MUTED] {
            let back = invert_lightness(invert_lightness(c));
            for shift in [0, 8, 16] {
                let a = ((c >> shift) & 0xFF) as i32;
                let b = ((back >> shift) & 0xFF) as i32;
                assert!(
                    (a - b).abs() <= 3,
                    "color {c:08x} channel {shift}: {a} vs {b}"
                );
            }
        }
        assert!(luma(invert_lightness(PAPER)) < luma(invert_lightness(INK)));
    }

    #[test]
    fn saved_state_roundtrip_and_corrupt_input() {
        let mut s = SavedState::default();
        s.tabs.push(SavedTab {
            left: PathBuf::from(r"C:\a"),
            right: PathBuf::from(r"D:\b"),
            active: 1,
            dual: true,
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
        for width in [200, 400, 1200] {
            let [a, b, c] = columns(RECT::new(0, 0, width, 20));
            assert!(a.right <= b.left, "width {width}");
            assert!(b.right <= c.left, "width {width}");
        }
    }
}
