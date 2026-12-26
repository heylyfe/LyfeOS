//! Storage: a small, dependency-free Win32/GDI front end for the
//! `lyfe-storage` engine.
//!
//! Features: interactive treemap with drill-down, folder list, largest files,
//! logical/allocated/physical metric switch, search filter, drive and folder
//! choice, background scan with progress and cancellation, and cached folder
//! sizes loaded at startup. Buttons and lists are real Windows controls (owner
//! drawn), so Tab, the arrow keys and screen readers work with them.

#![cfg_attr(not(test), windows_subsystem = "windows")]

/// Explorer's approved, contrast-tested colours; Storage follows its design.
#[allow(dead_code)]
#[path = "../../../../explorer/src/palette.rs"]
mod palette;
mod ui;
mod win32;

use std::ffi::c_void;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Instant;

use lyfe_storage::engine::{ScanSummary, StorageEngine};
use lyfe_storage::model::{Metric, Tree};
use lyfe_storage::treemap::{squarify, Rect};
use lyfe_storage::walk::Progress;
use ui::{scale, text_width, Canvas, Fonts, Icon, Theme, ThemeKind};
use win32::*;

const SEARCH_HINT: &str = "Search this folder";
const FOLDERS_TITLE: &str = "Folders";
const FILES_TITLE: &str = "Largest files in this folder";
/// How many files the list holds; it scrolls when they do not all fit.
const TOP_FILES: usize = 50;
/// Folder rows kept in the sidebar list.
const MAX_FOLDERS: usize = 2000;

/// Brushes and colours handed out by WM_CTLCOLOR*, outside the lock because
/// Windows can ask for them while the app state is in use.
static BRUSH_WINDOW: AtomicIsize = AtomicIsize::new(0);
static BRUSH_CARD: AtomicIsize = AtomicIsize::new(0);
static TEXT_COLOR: AtomicIsize = AtomicIsize::new(0);
static CARD_COLOR: AtomicIsize = AtomicIsize::new(0);
static MUTED_COLOR: AtomicIsize = AtomicIsize::new(0);
static SEARCH_FONT: AtomicIsize = AtomicIsize::new(0);
/// The control under the mouse, and the row for a list.
static HOVER_CONTROL: AtomicIsize = AtomicIsize::new(0);
static HOVER_ROW: AtomicIsize = AtomicIsize::new(-1);

// --- Layout -----------------------------------------------------------------

#[derive(Default)]
struct Layout {
    toolbar: RECT,
    search: RECT,
    side: RECT,
    folders: RECT,
    map_card: RECT,
    crumb: RECT,
    treemap: RECT,
    files_card: RECT,
    columns: RECT,
    files: RECT,
    empty: RECT,
    status: RECT,
}

impl Layout {
    fn new(w: i32, h: i32, dpi: u32) -> Layout {
        let s = |v| scale(v, dpi);
        let box_ = |l: i32, t: i32, r: i32, b: i32| RECT {
            left: l,
            top: t,
            right: r.max(l),
            bottom: b.max(t),
        };
        let toolbar = box_(0, 0, w, s(56));
        let status = box_(0, (h - s(30)).max(toolbar.bottom), w, h);
        let body = box_(0, toolbar.bottom, w, status.top);
        let search_w = s(240).min(w / 3);
        let search = box_(w - s(12) - search_w, s(11), w - s(12), s(45));
        let side_w = s(272).min(w * 3 / 10);
        let side = box_(0, body.top, side_w, body.bottom);
        let folders = box_(
            s(8),
            side.top + s(40),
            side.right - s(4),
            side.bottom - s(8),
        );
        let right = box_(
            side.right + s(4),
            body.top + s(8),
            w - s(12),
            body.bottom - s(8),
        );
        // Header, column names and about five rows, never more than 2/5 of the height.
        let files_h = s(40 + 24 + 5 * 34 + 8).min(body.h() * 2 / 5);
        let files_card = box_(
            right.left,
            right.bottom - files_h,
            right.right,
            right.bottom,
        );
        let map_card = box_(right.left, right.top, right.right, files_card.top - s(8));
        let crumb = box_(
            map_card.left + s(16),
            map_card.top + s(4),
            map_card.right - s(16),
            map_card.top + s(40),
        );
        let treemap = box_(
            map_card.left + s(8),
            crumb.bottom,
            map_card.right - s(8),
            map_card.bottom - s(8),
        );
        let columns = box_(
            files_card.left + s(8),
            files_card.top + s(40),
            files_card.right - s(8),
            files_card.top + s(64),
        );
        let files = box_(
            columns.left,
            columns.bottom,
            columns.right,
            files_card.bottom - s(6),
        );
        let empty = box_(s(12), body.top + s(8), w - s(12), body.bottom - s(8));
        Layout {
            toolbar,
            search,
            side,
            folders,
            map_card,
            crumb,
            treemap,
            files_card,
            columns,
            files,
            empty,
            status,
        }
    }
}

/// Where the parts of the first-run panel go.
struct Welcome {
    icon: RECT,
    title: RECT,
    text: RECT,
    tiles: Vec<RECT>,
    target: RECT,
    action: RECT,
}

impl Welcome {
    fn new(card: RECT, tiles: usize, dpi: u32) -> Welcome {
        let s = |v| scale(v, dpi);
        let width = s(624).min(card.w() - s(32)).max(0);
        let left = card.left + (card.w() - width) / 2;
        let columns = 3;
        let rows = tiles.div_ceil(columns).max(1) as i32;
        let tile_w = (width - s(8) * 2) / columns as i32;
        let (icon_h, title_h, text_h, tile_h) = (s(48), s(36), s(44), s(68));
        let total = icon_h
            + s(12)
            + title_h
            + s(4)
            + text_h
            + s(20)
            + rows * tile_h
            + (rows - 1) * s(8)
            + s(16)
            + s(24)
            + s(12)
            + s(40);
        let mut y = card.top + ((card.h() - total) / 2).max(s(8));
        let row = |y: i32, h: i32| RECT::new(left, y, width, h);
        let icon = RECT::new(card.left + (card.w() - icon_h) / 2, y, icon_h, icon_h);
        y += icon_h + s(12);
        let title = row(y, title_h);
        y += title_h + s(4);
        let text = row(y, text_h);
        y += text_h + s(20);
        let tiles = (0..tiles)
            .map(|i| {
                RECT::new(
                    left + (i % columns) as i32 * (tile_w + s(8)),
                    y + (i / columns) as i32 * (tile_h + s(8)),
                    tile_w,
                    tile_h,
                )
            })
            .collect();
        y += rows * tile_h + (rows - 1) * s(8) + s(16);
        let target = row(y, s(24));
        y += s(24) + s(12);
        let action = RECT::new(card.left + (card.w() - s(220)) / 2, y, s(220), s(40));
        Welcome {
            icon,
            title,
            text,
            tiles,
            target,
            action,
        }
    }
}

/// Name, folder and size columns of a file row `width` pixels wide.
fn file_columns(width: i32, dpi: u32) -> [(i32, i32); 3] {
    let s = |v| scale(v, dpi);
    let size_left = (width - s(100)).max(0);
    let name_left = s(36);
    let folder_left = name_left + ((size_left - name_left) * 9 / 20).max(0);
    [
        (name_left, folder_left - s(12)),
        (folder_left, size_left - s(12)),
        (size_left, width - s(12)),
    ]
}

// --- Data -------------------------------------------------------------------

struct Cell {
    id: u32,
    rect: RECT,
    is_dir: bool,
    color: usize,
    inner: Vec<(u32, RECT)>,
}

struct ScanShared {
    cancel: Arc<AtomicBool>,
    progress: Arc<Progress>,
    result: Mutex<Option<(StorageEngine, ScanSummary)>>,
}

struct Drive {
    path: PathBuf,
    name: String,
    free: u64,
    total: u64,
}

/// Fixed and removable drives that have something in them.
fn drives() -> Vec<Drive> {
    let mut out = Vec::new();
    let mask = unsafe { GetLogicalDrives() };
    for bit in 0..26u8 {
        if mask & (1 << bit) == 0 {
            continue;
        }
        let letter = (b'A' + bit) as char;
        let root = format!("{letter}:\\");
        let w = wide(&root);
        let kind = unsafe { GetDriveTypeW(w.as_ptr()) };
        if kind != 2 && kind != 3 {
            continue;
        }
        let (mut free, mut total) = (0u64, 0u64);
        if unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) }
            == 0
        {
            continue;
        }
        let mut label = [0u16; 64];
        let none = std::ptr::null_mut::<u32>();
        let named = unsafe {
            GetVolumeInformationW(
                w.as_ptr(),
                label.as_mut_ptr(),
                64,
                none,
                none,
                none,
                std::ptr::null_mut(),
                0,
            )
        };
        let len = label.iter().position(|&c| c == 0).unwrap_or(0);
        let label = if named != 0 && len > 0 {
            String::from_utf16_lossy(&label[..len])
        } else {
            "Local Disk".to_string()
        };
        out.push(Drive {
            path: PathBuf::from(root),
            name: format!("{label} ({letter}:)"),
            free,
            total,
        });
    }
    out.truncate(5);
    out
}

/// Stand-ins for `--render`, so pictures never show this PC's drives.
fn sample_drives() -> Vec<Drive> {
    let gb = 1u64 << 30;
    [
        ("Local Disk (C:)", r"C:\", 101, 476),
        ("Data (D:)", r"D:\", 288, 477),
    ]
    .into_iter()
    .map(|(name, path, free, total)| Drive {
        path: PathBuf::from(path),
        name: name.to_string(),
        free: free * gb,
        total: total * gb,
    })
    .collect()
}

fn cache_path() -> PathBuf {
    std::env::var_os("LYFE_STORAGE_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join("LyfeOS")
                .join("storage")
                .join("storage-prototype.snap")
        })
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

/// 1234567 as "1,234,567".
fn fmt_count(v: u64) -> String {
    let digits = v.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn plural(v: u64, one: &str) -> String {
    format!("{} {one}{}", fmt_count(v), if v == 1 { "" } else { "s" })
}

fn metric_name(m: Metric) -> &'static str {
    match m {
        Metric::Logical => "Logical",
        Metric::Allocated => "Allocated",
        Metric::Physical => "Physical",
    }
}

/// A stable colour number (0 to 5) for a file's extension.
fn kind_color(name: &str) -> usize {
    let ext = Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut h = 0x811C_9DC5u32;
    for b in ext.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h as usize % 6
}

/// A path as a trail, dropping leading folders until it fits.
fn trail(path: &str, font: HFONT, width: i32) -> String {
    let parts: Vec<&str> = path.split('\\').filter(|p| !p.is_empty()).collect();
    for skip in 0..parts.len() {
        let mut text = parts[skip..].join("  ›  ");
        if skip > 0 {
            text = format!("…  ›  {text}");
        }
        if text_width(font, &text) <= width {
            return text;
        }
    }
    parts.last().unwrap_or(&"").to_string()
}

fn treemap_rects(weights: &[u64], area: RECT) -> Vec<RECT> {
    squarify(
        weights,
        Rect::new(
            area.left as f32,
            area.top as f32,
            area.w().max(0) as f32,
            area.h().max(0) as f32,
        ),
    )
    .into_iter()
    // Edges are rounded, not sizes, so neighbours never overlap or leave gaps.
    .map(|r| RECT {
        left: r.x.round() as i32,
        top: r.y.round() as i32,
        right: (r.x + r.w).round() as i32,
        bottom: (r.y + r.h).round() as i32,
    })
    .collect()
}

// --- App --------------------------------------------------------------------

#[derive(Default)]
struct Controls {
    scan: HWND,
    cancel: HWND,
    up: HWND,
    choose: HWND,
    metric: HWND,
    search: HWND,
    /// Drive tiles of the first-run panel, then its folder tile.
    tiles: Vec<HWND>,
    hero: HWND,
    folders: HWND,
    files: HWND,
}

struct App {
    hwnd: HWND,
    ctl: Controls,
    dpi: u32,
    theme: Theme,
    /// Set by `--theme`; otherwise the theme follows Windows.
    forced: Option<ThemeKind>,
    fonts: Fonts,
    root: PathBuf,
    cache: PathBuf,
    drives: Vec<Drive>,
    engine: StorageEngine,
    current: u32,
    metric: Metric,
    filter: String,
    hover: Option<u32>,
    selected: Option<u32>,
    scan: Option<Arc<ScanShared>>,
    scan_started: Instant,
    exit_after_scan: bool,
    status: String,
    client: RECT,
    layout: Layout,
    cells: Vec<Cell>,
    folder_ids: Vec<u32>,
    file_ids: Vec<u32>,
}

static APP: OnceLock<Mutex<App>> = OnceLock::new();

/// The app state, unless a message arrived while it is already in use (Windows
/// sends some back at once). Every change ends in a repaint of the window and
/// its controls, so a draw skipped here happens a moment later.
fn app() -> Option<MutexGuard<'static, App>> {
    APP.get().and_then(|a| a.try_lock().ok())
}

impl App {
    fn has_tree(&self) -> bool {
        self.engine.tree().is_some()
    }

    fn s(&self, v: i32) -> i32 {
        scale(v, self.dpi)
    }

    /// Loads the cached scan. With no folder on the command line, Scan then
    /// repeats the scan that is on screen.
    fn load_cache(&mut self, root_given: bool) {
        if !self.cache.exists() {
            return;
        }
        match self.engine.load_cache(&self.cache) {
            Ok(()) => {
                self.status = "Showing your last scan. Press F5 to scan again.".into();
                if let Some(tree) = self.engine.tree() {
                    if !root_given {
                        self.root = tree.path(0);
                    }
                }
            }
            Err(e) => self.status = format!("The last scan could not be read: {e}"),
        }
    }

    fn start_scan(&mut self) {
        if self.scan.is_some() {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(Progress::default());
        let shared = Arc::new(ScanShared {
            cancel: Arc::clone(&cancel),
            progress: Arc::clone(&progress),
            result: Mutex::new(None),
        });
        self.scan = Some(Arc::clone(&shared));
        self.scan_started = Instant::now();
        let hwnd = self.hwnd;
        let root = self.root.clone();
        let cache = self.cache.clone();
        std::thread::spawn(move || {
            let mut engine = StorageEngine::new();
            let threads = std::thread::available_parallelism()
                .map(|n| n.get().min(8))
                .unwrap_or(4);
            let summary = engine.scan_path(&root, cancel, progress, threads);
            if !summary.cancelled {
                if let Some(parent) = cache.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = engine.save_cache(&cache);
            }
            *shared.result.lock().unwrap() = Some((engine, summary));
            unsafe {
                PostMessageW(hwnd, WM_APP_DONE, 0, 0);
            }
        });
        unsafe {
            SetTimer(self.hwnd, TIMER_ID, 100, std::ptr::null());
        }
        self.status = format!("Scanning {}…", self.root.display());
    }

    fn cancel_scan(&mut self) {
        if let Some(s) = &self.scan {
            s.cancel.store(true, Ordering::Relaxed);
            self.status = "Cancelling…".to_string();
        }
    }

    fn finish_scan(&mut self) {
        let Some(shared) = self.scan.take() else {
            return;
        };
        unsafe {
            KillTimer(self.hwnd, TIMER_ID);
        }
        if let Some((engine, summary)) = shared.result.lock().unwrap().take() {
            self.engine = engine;
            self.current = 0;
            self.selected = None;
            self.hover = None;
            let seconds = summary.elapsed.as_secs_f64();
            self.status = if summary.cancelled {
                format!("Scan cancelled after {seconds:.1} s. Showing what was found so far.")
            } else {
                let mut text = format!(
                    "Scanned {} in {seconds:.1} s",
                    plural(summary.entries, "item")
                );
                if summary.skipped > 0 {
                    text += &format!(" · {} could not be read", fmt_count(summary.skipped.into()));
                }
                text
            };
        }
        if self.exit_after_scan {
            unsafe {
                PostMessageW(self.hwnd, 0x0010 /* WM_CLOSE */, 0, 0);
            }
        }
    }

    fn up(&mut self) {
        if let Some(p) = self.engine.tree().and_then(|t| t.parent(self.current)) {
            self.navigate(p);
        }
    }

    fn navigate(&mut self, id: u32) {
        self.current = id;
        self.selected = None;
        self.hover = None;
    }

    fn next_metric(&mut self) {
        self.metric = match self.metric {
            Metric::Logical => Metric::Allocated,
            Metric::Allocated => Metric::Physical,
            Metric::Physical => Metric::Logical,
        };
    }

    // --- Controls -----------------------------------------------------------

    /// Brings every control and the treemap in line with the state.
    fn sync(&mut self) {
        let (w, h) = (self.client.w().max(1), self.client.h().max(1));
        self.layout = Layout::new(w, h, self.dpi);
        let tree = self.has_tree();
        let scanning = self.scan.is_some();
        let can_up = self
            .engine
            .tree()
            .is_some_and(|t| t.parent(self.current).is_some());

        set_text(
            self.ctl.metric,
            &format!("Size: {}", metric_name(self.metric)),
        );
        set_text(
            self.ctl.hero,
            if scanning {
                "Cancel scan"
            } else {
                "Scan this folder"
            },
        );
        for (&tile, d) in self.ctl.tiles.iter().zip(&self.drives) {
            // The text is what a screen reader says; the picture is drawn.
            let selected = if d.path == self.root {
                ", selected"
            } else {
                ""
            };
            set_text(
                tile,
                &format!(
                    "{}, {} free of {}{selected}",
                    d.name,
                    fmt_size(d.free),
                    fmt_size(d.total)
                ),
            );
        }

        // Toolbar: buttons as wide as their words.
        let gap = self.s(8);
        let mut x = self.s(12);
        for control in [
            self.ctl.scan,
            self.ctl.cancel,
            self.ctl.up,
            self.ctl.choose,
            self.ctl.metric,
        ] {
            let width = text_width(self.fonts.body, &window_text(control)) + self.s(24 + 28);
            place(control, RECT::new(x, self.s(11), width, self.s(34)), true);
            x += width + gap;
            if control == self.ctl.cancel {
                x += self.s(8);
            }
        }
        let field = self.layout.search;
        let line = self.s(20);
        let top = field.top + (field.h() - line) / 2;
        place(
            self.ctl.search,
            RECT {
                left: field.left + self.s(34),
                top,
                right: field.right - self.s(8),
                bottom: top + line,
            },
            tree && field.left > x,
        );

        unsafe {
            EnableWindow(self.ctl.scan, !scanning as i32);
            EnableWindow(self.ctl.cancel, scanning as i32);
            EnableWindow(self.ctl.up, can_up as i32);
            EnableWindow(self.ctl.choose, !scanning as i32);
            EnableWindow(self.ctl.metric, tree as i32);
        }

        let welcome = Welcome::new(self.layout.empty, self.ctl.tiles.len(), self.dpi);
        for (&tile, r) in self.ctl.tiles.iter().zip(&welcome.tiles) {
            place(tile, *r, !tree && !scanning);
        }
        place(self.ctl.hero, welcome.action, !tree);

        self.fill_views();

        let folders = tree && !self.folder_ids.is_empty();
        let files = tree && !self.file_ids.is_empty();
        unsafe {
            SendMessageW(self.ctl.folders, LB_SETITEMHEIGHT, 0, self.s(40) as LPARAM);
            SendMessageW(self.ctl.files, LB_SETITEMHEIGHT, 0, self.s(34) as LPARAM);
        }
        place(self.ctl.folders, self.layout.folders, folders);
        place(self.ctl.files, self.layout.files, files);
        unsafe {
            // Keep the keyboard on a control that can still be used.
            let focus = GetFocus();
            if focus != 0 && focus != self.hwnd && (IsWindowEnabled(focus) == 0 || !shown(focus)) {
                SetFocus(if scanning {
                    self.ctl.cancel
                } else {
                    self.ctl.scan
                });
            }
            RedrawWindow(
                self.hwnd,
                std::ptr::null(),
                0,
                RDW_INVALIDATE | RDW_ALLCHILDREN,
            );
        }
    }

    /// Rebuilds the folder list, the treemap and the largest files.
    fn fill_views(&mut self) {
        self.folder_ids.clear();
        self.file_ids.clear();
        self.cells.clear();
        let dpi = self.dpi;
        let s = |v| scale(v, dpi);
        let mut folder_names = Vec::new();
        let mut file_names = Vec::new();
        if let Some(tree) = self.engine.tree() {
            if self.current as usize >= tree.len() {
                self.current = 0;
            }
            let cur = self.current;
            let metric = self.metric;
            let filter = self.filter.to_lowercase();
            let matches =
                |id: u32| filter.is_empty() || tree.name(id).to_lowercase().contains(&filter);
            let mut kids: Vec<u32> = tree.children(cur).filter(|&c| matches(c)).collect();
            kids.sort_by_cached_key(|&k| (std::cmp::Reverse(tree.weight(k, metric)), tree.name(k)));

            for &id in kids.iter().filter(|&&c| tree.is_dir(c)).take(MAX_FOLDERS) {
                self.folder_ids.push(id);
                folder_names.push(format!(
                    "{}, {}",
                    tree.name(id),
                    fmt_size(tree.weight(id, metric))
                ));
            }

            kids.truncate(1500);
            let weights = |ids: &[u32]| -> Vec<u64> {
                ids.iter().map(|&k| tree.weight(k, metric).max(1)).collect()
            };
            let rects = treemap_rects(&weights(&kids), self.layout.treemap);
            for (i, (&id, r)) in kids.iter().zip(rects).enumerate() {
                if r.w() < 3 || r.h() < 3 {
                    continue;
                }
                let is_dir = tree.is_dir(id);
                let color = if is_dir {
                    i % 6
                } else {
                    kind_color(&tree.name(id))
                };
                // A folder big enough to read shows what is inside it.
                let mut inner = Vec::new();
                if is_dir && r.w() > s(110) && r.h() > s(100) {
                    let mut children: Vec<u32> = tree.children(id).collect();
                    children.sort_by_key(|&k| std::cmp::Reverse(tree.weight(k, metric)));
                    children.truncate(60);
                    let area = RECT {
                        left: r.left + s(6),
                        top: r.top + s(48),
                        right: r.right - s(6),
                        bottom: r.bottom - s(6),
                    };
                    let rects = treemap_rects(&weights(&children), area);
                    for (&child, c) in children.iter().zip(rects) {
                        if c.w() >= s(6) && c.h() >= s(6) {
                            inner.push((child, c));
                        }
                    }
                }
                self.cells.push(Cell {
                    id,
                    rect: r,
                    is_dir,
                    color,
                    inner,
                });
            }

            for id in tree.top_files(cur, TOP_FILES, metric) {
                if !matches(id) {
                    continue;
                }
                self.file_ids.push(id);
                file_names.push(format!(
                    "{}, {}, in {}",
                    tree.name(id),
                    fmt_size(tree.weight(id, metric)),
                    tree.parent(id)
                        .map(|p| tree.path(p).display().to_string())
                        .unwrap_or_default()
                ));
            }
        }
        fill_list(
            self.ctl.folders,
            &folder_names,
            &self.folder_ids,
            self.selected,
        );
        fill_list(self.ctl.files, &file_names, &self.file_ids, self.selected);
    }

    fn set_theme(&mut self) {
        self.theme = match self.forced {
            Some(kind) => Theme::new(kind),
            None => Theme::current(),
        };
        unsafe {
            for (slot, color) in [
                (&BRUSH_WINDOW, self.theme.window),
                (&BRUSH_CARD, self.theme.card),
            ] {
                let old = slot.swap(CreateSolidBrush(color), Ordering::Relaxed);
                if old != 0 {
                    DeleteObject(old);
                }
            }
            TEXT_COLOR.store(self.theme.text as isize, Ordering::Relaxed);
            CARD_COLOR.store(self.theme.card as isize, Ordering::Relaxed);
            MUTED_COLOR.store(self.theme.muted as isize, Ordering::Relaxed);
            let dark = self.theme.dark as i32;
            const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
            DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&raw const dark).cast(),
                4,
            );
            let style = wide(if self.theme.dark {
                "DarkMode_Explorer"
            } else {
                "Explorer"
            });
            for control in [self.ctl.folders, self.ctl.files, self.ctl.search] {
                SetWindowTheme(control, style.as_ptr(), std::ptr::null());
            }
        }
    }

    fn set_dpi(&mut self, dpi: u32) {
        self.dpi = dpi.max(96);
        self.fonts.delete();
        self.fonts = Fonts::new(self.dpi);
        SEARCH_FONT.store(self.fonts.body, Ordering::Relaxed);
        unsafe {
            SendMessageW(self.ctl.search, WM_SETFONT, self.fonts.body as usize, 1);
            let icon = ui::app_icon(self.s(32), self.theme.accent);
            SendMessageW(self.hwnd, WM_SETICON, 1, icon);
            SendMessageW(self.hwnd, WM_SETICON, 0, icon);
        }
    }

    // --- Mouse on the treemap -----------------------------------------------

    fn cell_at(&self, x: i32, y: i32) -> Option<&Cell> {
        self.cells.iter().find(|c| c.rect.contains(x, y))
    }

    fn click(&mut self, x: i32, y: i32, double: bool) {
        unsafe {
            SetFocus(self.hwnd);
        }
        let Some((id, is_dir)) = self.cell_at(x, y).map(|c| (c.id, c.is_dir)) else {
            return;
        };
        self.selected = Some(id);
        if double && is_dir {
            self.navigate(id);
        }
    }

    fn mouse_move(&mut self, x: i32, y: i32) {
        let hover = self.cell_at(x, y).map(|c| c.id);
        if hover != self.hover {
            self.hover = hover;
            unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
        }
    }

    /// Marks the selected item in both lists and repaints.
    fn show_selection(&self) {
        for (list, ids) in [
            (self.ctl.folders, &self.folder_ids),
            (self.ctl.files, &self.file_ids),
        ] {
            let index = self
                .selected
                .and_then(|s| ids.iter().position(|&i| i == s))
                .unwrap_or(usize::MAX); // -1 clears the selection
            unsafe { SendMessageW(list, LB_SETCURSEL, index, 0) };
        }
        unsafe {
            RedrawWindow(
                self.hwnd,
                std::ptr::null(),
                0,
                RDW_INVALIDATE | RDW_ALLCHILDREN,
            )
        };
    }

    // --- Painting -----------------------------------------------------------

    fn paint(&self, to: HDC) {
        if let Some(mut g) = Canvas::new(self.client.w(), self.client.h()) {
            self.draw(&mut g);
            g.blit(to, 0, 0);
        }
    }

    fn draw(&self, g: &mut Canvas) {
        let t = &self.theme;
        let l = &self.layout;
        g.fill(self.client, t.window);
        g.fill(
            RECT::new(0, l.toolbar.bottom - 1, l.toolbar.w(), 1),
            t.border,
        );
        if shown(self.ctl.search) {
            let focused = unsafe { GetFocus() } == self.ctl.search;
            g.round(l.search, self.s(8), t.card);
            if focused {
                g.ring(l.search, self.s(8), self.s(2), t.accent);
            } else {
                g.ring(l.search, self.s(8), 1, t.border);
            }
            g.icon(
                Icon::Search,
                l.search.left + self.s(10),
                l.search.top + (l.search.h() - self.s(16)) / 2,
                self.s(16),
                t.muted,
            );
        }
        if self.has_tree() {
            self.draw_views(g);
        } else {
            self.draw_welcome(g);
        }
        self.draw_status(g);
    }

    fn card(&self, g: &mut Canvas, r: RECT) {
        g.round(r, self.s(12), self.theme.card);
        g.ring(r, self.s(12), 1, self.theme.border);
    }

    fn draw_welcome(&self, g: &mut Canvas) {
        let t = &self.theme;
        self.card(g, self.layout.empty);
        let w = Welcome::new(self.layout.empty, self.ctl.tiles.len(), self.dpi);
        g.icon(Icon::Treemap, w.icon.left, w.icon.top, w.icon.w(), t.accent);
        let scanning = self.scan.as_ref();
        g.label(
            w.title,
            if scanning.is_some() {
                "Measuring your folders"
            } else {
                "See what is filling your drives"
            },
            self.fonts.title,
            t.text,
            DT_CENTER,
        );
        let explanation = if scanning.is_some() {
            "You can keep using your PC.\nThe map appears when the scan is done."
        } else {
            "Storage measures every folder and shows the biggest first.\n\
             It only reads: nothing is moved or deleted."
        };
        g.text(
            w.text,
            explanation,
            self.fonts.body,
            t.muted,
            DT_CENTER | DT_WORDBREAK,
        );
        if let Some(scan) = scanning {
            // The numbers take the place of the drive tiles.
            let area = w.tiles.first().map_or(w.target, |tile| RECT {
                top: tile.top,
                bottom: tile.bottom,
                ..w.target
            });
            g.label(
                area,
                &self.progress(scan),
                self.fonts.strong,
                t.text,
                DT_CENTER,
            );
        }
        let verb = if scanning.is_some() {
            "Scanning"
        } else {
            "Ready to scan"
        };
        g.label(
            w.target,
            &format!("{verb}: {}", self.root.display()),
            self.fonts.body,
            t.text,
            DT_CENTER,
        );
    }

    fn progress(&self, scan: &ScanShared) -> String {
        format!(
            "{} · {} · {:.0} s",
            plural(scan.progress.entries.load(Ordering::Relaxed), "item"),
            fmt_size(scan.progress.bytes.load(Ordering::Relaxed)),
            self.scan_started.elapsed().as_secs_f64()
        )
    }

    fn draw_views(&self, g: &mut Canvas) {
        let Some(tree) = self.engine.tree() else {
            return;
        };
        let t = &self.theme;
        let l = &self.layout;
        let f = &self.fonts;
        let filtered = !self.filter.is_empty();

        let side_text = |top: i32, height: i32| RECT {
            left: self.s(20),
            top,
            right: l.side.right - self.s(8),
            bottom: top + height,
        };
        g.label(
            side_text(l.side.top + self.s(8), self.s(30)),
            FOLDERS_TITLE,
            f.strong,
            t.text,
            DT_LEFT,
        );
        if self.folder_ids.is_empty() {
            g.label(
                side_text(l.folders.top, self.s(32)),
                if filtered {
                    "No folder matches"
                } else {
                    "No subfolders"
                },
                f.body,
                t.muted,
                DT_LEFT,
            );
        }

        self.card(g, l.map_card);
        let total = fmt_size(tree.weight(self.current, self.metric));
        let room = l.crumb.w() - text_width(f.strong, &total) - self.s(16);
        let path = tree.path(self.current).display().to_string();
        g.label(
            RECT {
                right: l.crumb.left + room,
                ..l.crumb
            },
            &trail(&path, f.body, room),
            f.body,
            t.text,
            DT_LEFT,
        );
        g.label(l.crumb, &total, f.strong, t.text, DT_RIGHT);
        if self.cells.is_empty() {
            g.label(
                l.treemap,
                if filtered {
                    "Nothing here matches your search"
                } else {
                    "This folder is empty"
                },
                f.body,
                t.muted,
                DT_CENTER,
            );
        }
        for cell in &self.cells {
            self.draw_cell(g, tree, cell);
        }

        self.card(g, l.files_card);
        g.label(
            RECT {
                left: l.files_card.left + self.s(16),
                top: l.files_card.top + self.s(8),
                right: l.files_card.right - self.s(16),
                bottom: l.files_card.top + self.s(38),
            },
            FILES_TITLE,
            f.strong,
            t.text,
            DT_LEFT,
        );
        // The rows are narrower than the card when the list shows a scroll bar.
        let mut rows = RECT::default();
        unsafe { GetClientRect(self.ctl.files, &mut rows) };
        let width = if shown(self.ctl.files) {
            rows.w()
        } else {
            l.columns.w()
        };
        for ((left, right), (name, align)) in file_columns(width, self.dpi).into_iter().zip([
            ("Name", DT_LEFT),
            ("Folder", DT_LEFT),
            ("Size", DT_RIGHT),
        ]) {
            g.label(
                RECT {
                    left: l.columns.left + left,
                    right: l.columns.left + right,
                    ..l.columns
                },
                name,
                f.small,
                t.muted,
                align,
            );
        }
        g.fill(
            RECT::new(l.columns.left, l.columns.bottom - 1, l.columns.w(), 1),
            t.border,
        );
        if self.file_ids.is_empty() {
            g.label(
                l.files,
                if filtered {
                    "No large file matches"
                } else {
                    "No files"
                },
                f.body,
                t.muted,
                DT_CENTER,
            );
        }
    }

    fn draw_cell(&self, g: &mut Canvas, tree: &Tree, cell: &Cell) {
        let t = &self.theme;
        let f = &self.fonts;
        let r = cell
            .rect
            .inset(self.s(2).min(cell.rect.w().min(cell.rect.h()) / 4));
        let radius = self.s(6);
        let color = t.tiles[cell.color];
        g.round(r, radius, color);
        if t.contrast {
            g.ring(r, radius, 1, t.text);
        }
        for &(id, c) in &cell.inner {
            let c = c.inset(self.s(1));
            g.round(c, self.s(4), mix(color, t.card, 0.55));
            if t.contrast {
                g.ring(c, self.s(4), 1, t.text);
            }
            if c.w() > self.s(64) && c.h() > self.s(24) {
                g.label(
                    RECT {
                        left: c.left + self.s(6),
                        top: c.top + self.s(3),
                        right: c.right - self.s(4),
                        bottom: c.top + self.s(21),
                    },
                    &tree.name(id),
                    f.small,
                    t.text,
                    DT_LEFT,
                );
            }
        }
        if r.w() > self.s(52) && r.h() > self.s(28) {
            let line = |top: i32, height: i32| RECT {
                left: r.left + self.s(8),
                top: r.top + self.s(top),
                right: r.right - self.s(6),
                bottom: r.top + self.s(top + height),
            };
            g.label(line(5, 20), &tree.name(cell.id), f.strong, t.text, DT_LEFT);
            if r.h() > self.s(46) {
                let size = fmt_size(tree.weight(cell.id, self.metric));
                g.label(line(25, 17), &size, f.small, t.text, DT_LEFT);
            }
        }
        if self.selected == Some(cell.id) {
            g.ring(r, radius, self.s(3), t.accent);
        } else if self.hover == Some(cell.id) {
            g.ring(r, radius, self.s(2), t.text);
        }
    }

    fn draw_status(&self, g: &mut Canvas) {
        let t = &self.theme;
        let l = &self.layout;
        g.fill(RECT::new(0, l.status.top, l.status.w(), 1), t.border);
        let mut right = l.status.right - self.s(16);
        if let Some(tree) = self.engine.tree() {
            let counts = format!(
                "{} · {}",
                plural(tree.files(0).into(), "file"),
                plural(tree.dirs(0).into(), "folder")
            );
            let width = text_width(self.fonts.small, &counts);
            g.label(
                RECT {
                    left: right - width,
                    right,
                    ..l.status
                },
                &counts,
                self.fonts.small,
                t.muted,
                DT_RIGHT,
            );
            right -= width + self.s(24);
        }
        let pointed = self.hover.or(self.selected);
        let text = match (&self.scan, pointed, self.engine.tree()) {
            (Some(scan), _, _) => {
                format!("Scanning {} · {}", self.root.display(), self.progress(scan))
            }
            (None, Some(id), Some(tree)) if (id as usize) < tree.len() => format!(
                "{}  —  {}",
                tree.path(id).display(),
                fmt_size(tree.weight(id, self.metric))
            ),
            _ if self.status.is_empty() => "Choose a drive or folder, then press Scan.".to_string(),
            _ => self.status.clone(),
        };
        g.label(
            RECT {
                left: l.status.left + self.s(16),
                right,
                ..l.status
            },
            &text,
            self.fonts.small,
            t.text,
            DT_LEFT,
        );
    }

    // --- Owner-drawn controls -------------------------------------------------

    fn draw_item(&self, item: &DRAWITEMSTRUCT) {
        let r = item.rcItem;
        let Some(mut g) = Canvas::new(r.w(), r.h()) else {
            return;
        };
        let local = RECT::new(0, 0, r.w(), r.h());
        if item.CtlType == ODT_LISTBOX {
            self.draw_row(&mut g, item, local);
        } else {
            self.draw_button(&mut g, item, local);
        }
        g.blit(item.hDC, r.left, r.top);
    }

    fn draw_button(&self, g: &mut Canvas, item: &DRAWITEMSTRUCT, r: RECT) {
        let t = &self.theme;
        let id = item.CtlID as i32;
        let disabled = item.itemState & ODS_DISABLED != 0;
        let pressed = item.itemState & ODS_SELECTED != 0;
        let hovered = !disabled && HOVER_CONTROL.load(Ordering::Relaxed) == item.hwndItem;
        let focused = item.itemState & ODS_FOCUS != 0 && item.itemState & ODS_NOFOCUSRECT == 0;
        let tile = self.ctl.tiles.contains(&item.hwndItem);
        let in_card = tile || item.hwndItem == self.ctl.hero;
        let primary = !disabled && (id == ID_SCAN || (id == ID_HERO && self.scan.is_none()));
        let radius = self.s(8);
        g.fill(r, if in_card { t.card } else { t.window });

        let (fill, ink) = if primary {
            let fill = if pressed {
                mix(t.accent, t.text, 0.3)
            } else if hovered {
                mix(t.accent, t.text, 0.15)
            } else {
                t.accent
            };
            (fill, t.on_accent)
        } else {
            let fill = if pressed {
                t.pressed
            } else if hovered {
                t.hover
            } else {
                t.card
            };
            let ink = if disabled {
                mix(t.muted, t.card, if t.contrast { 0.4 } else { 0.3 })
            } else {
                t.text
            };
            (fill, ink)
        };
        g.round(r, radius, fill);
        if !primary {
            let border = if t.contrast && (hovered || pressed) {
                t.accent
            } else {
                t.border
            };
            g.ring(r, radius, if t.contrast { self.s(2) } else { 1 }, border);
        }

        if tile {
            self.draw_tile(g, item.hwndItem, r, ink);
        } else {
            let text = window_text(item.hwndItem);
            let icon = match id {
                ID_SCAN => Some(Icon::Scan),
                ID_CANCEL => Some(Icon::Stop),
                ID_UP => Some(Icon::Up),
                ID_CHOOSE => Some(Icon::Folder),
                ID_METRIC => Some(Icon::Size),
                _ => None,
            };
            match icon {
                Some(icon) => {
                    let size = self.s(16);
                    g.icon(icon, self.s(13), (r.h() - size) / 2, size, ink);
                    let words = RECT {
                        left: self.s(13 + 24),
                        ..r
                    };
                    g.label(words, &text, self.fonts.body, ink, DT_LEFT);
                }
                None => g.label(r, &text, self.fonts.strong, ink, DT_CENTER),
            }
        }
        if focused {
            g.ring(r, radius, self.s(2), t.text);
            if primary {
                g.ring(
                    r.inset(self.s(2)),
                    radius - self.s(2),
                    self.s(2),
                    t.on_accent,
                );
            }
        }
    }

    /// A drive (name, how full, free space) or the "another folder" tile.
    fn draw_tile(&self, g: &mut Canvas, hwnd: HWND, r: RECT, ink: u32) {
        let t = &self.theme;
        let index = self.ctl.tiles.iter().position(|&h| h == hwnd).unwrap_or(0);
        let line = |top: i32, height: i32| RECT {
            left: self.s(44),
            top: self.s(top),
            right: r.right - self.s(12),
            bottom: self.s(top + height),
        };
        let drive = self.drives.get(index);
        let icon = if drive.is_some() {
            Icon::Drive
        } else {
            Icon::Folder
        };
        g.icon(
            icon,
            self.s(14),
            (r.h() - self.s(20)) / 2,
            self.s(20),
            t.accent,
        );
        match drive {
            Some(d) => {
                g.label(line(8, 22), &d.name, self.fonts.strong, ink, DT_LEFT);
                let bar = line(34, 4);
                g.round(bar, self.s(2), t.border);
                if d.total > 0 {
                    let used = (d.total - d.free.min(d.total)) as f64 / d.total as f64;
                    let full = RECT {
                        right: bar.left + (bar.w() as f64 * used) as i32,
                        ..bar
                    };
                    g.round(full, self.s(2), t.accent);
                }
                let free = format!("{} free of {}", fmt_size(d.free), fmt_size(d.total));
                g.label(line(43, 18), &free, self.fonts.small, ink, DT_LEFT);
                if d.path == self.root {
                    g.ring(r, self.s(8), self.s(2), t.accent);
                }
            }
            None => {
                g.label(
                    line(13, 22),
                    "Another folder…",
                    self.fonts.strong,
                    ink,
                    DT_LEFT,
                );
                g.label(line(35, 18), "Ctrl+O", self.fonts.small, ink, DT_LEFT);
            }
        }
    }

    fn draw_row(&self, g: &mut Canvas, item: &DRAWITEMSTRUCT, r: RECT) {
        let t = &self.theme;
        let folders = item.CtlID as i32 == ID_FOLDERS;
        let background = if folders { t.window } else { t.card };
        g.fill(r, background);
        let ids = if folders {
            &self.folder_ids
        } else {
            &self.file_ids
        };
        let (Some(tree), Some(&id)) = (self.engine.tree(), ids.get(item.itemID as usize)) else {
            return;
        };
        let selected = item.itemState & ODS_SELECTED != 0;
        let hovered = HOVER_CONTROL.load(Ordering::Relaxed) == item.hwndItem
            && HOVER_ROW.load(Ordering::Relaxed) == item.itemID as isize;
        let pill = RECT {
            left: r.left,
            top: r.top + 1,
            right: r.right - self.s(4),
            bottom: r.bottom - 1,
        };
        let radius = self.s(6);
        let (ink, soft) = if selected {
            g.round(pill, radius, t.selection);
            g.round(
                RECT::new(
                    pill.left,
                    pill.top + self.s(8),
                    self.s(3),
                    pill.h() - self.s(16),
                ),
                self.s(2),
                if t.contrast {
                    t.selection_text
                } else {
                    t.accent
                },
            );
            (t.selection_text, t.selection_text)
        } else {
            if hovered {
                if t.contrast {
                    g.ring(pill, radius, 1, t.accent);
                } else {
                    g.round(pill, radius, mix(background, t.text, 0.06));
                }
            }
            (t.text, t.muted)
        };
        let size = fmt_size(tree.weight(id, self.metric));
        let name = tree.name(id);
        if folders {
            g.icon(Icon::Folder, self.s(12), self.s(9), self.s(16), soft);
            let line = RECT {
                left: self.s(36),
                top: self.s(6),
                right: pill.right - self.s(8),
                bottom: self.s(28),
            };
            let size_w = text_width(self.fonts.small, &size);
            g.label(
                RECT {
                    right: line.right - size_w - self.s(8),
                    ..line
                },
                &name,
                self.fonts.body,
                ink,
                DT_LEFT,
            );
            g.label(line, &size, self.fonts.small, soft, DT_RIGHT);
            // Share of the biggest folder here.
            let biggest = self
                .folder_ids
                .first()
                .map_or(1, |&b| tree.weight(b, self.metric).max(1));
            let share = tree.weight(id, self.metric) as f64 / biggest as f64;
            let bar = RECT::new(line.left, self.s(31), line.w(), self.s(3));
            g.round(bar, self.s(2), mix(background, ink, 0.12));
            g.round(
                RECT {
                    right: bar.left + ((bar.w() as f64 * share) as i32).max(self.s(3)),
                    ..bar
                },
                self.s(2),
                if selected { ink } else { t.accent },
            );
        } else {
            let swatch = RECT::new(self.s(14), (r.h() - self.s(14)) / 2, self.s(11), self.s(14));
            g.round(swatch, self.s(2), t.tiles[kind_color(&name)]);
            g.ring(swatch, self.s(2), 1, soft);
            let folder = tree
                .parent(id)
                .map(|p| {
                    let full = tree.path(p);
                    match full.strip_prefix(tree.path(self.current)) {
                        Ok(rest) if !rest.as_os_str().is_empty() => rest.display().to_string(),
                        _ => "This folder".to_string(),
                    }
                })
                .unwrap_or_default();
            let [a, b, c] = file_columns(r.w(), self.dpi);
            let cell = |(left, right): (i32, i32)| RECT { left, right, ..r };
            g.label(cell(a), &name, self.fonts.body, ink, DT_LEFT);
            g.label(cell(b), &folder, self.fonts.small, soft, DT_LEFT);
            g.label(cell(c), &size, self.fonts.body, ink, DT_RIGHT);
        }
        if item.itemState & ODS_FOCUS != 0 && item.itemState & ODS_NOFOCUSRECT == 0 {
            g.ring(pill, radius, self.s(2), t.text);
        }
    }
}

// --- Control helpers --------------------------------------------------------

fn set_text(hwnd: HWND, text: &str) {
    if window_text(hwnd) != text {
        unsafe { SetWindowTextW(hwnd, wide(text).as_ptr()) };
    }
}

fn window_text(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    let mut buf = vec![0u16; len.max(0) as usize + 1];
    let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Whether the control itself is set to show, even in a hidden window.
fn shown(hwnd: HWND) -> bool {
    const GWL_STYLE: i32 = -16;
    unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_VISIBLE != 0 }
}

fn place(hwnd: HWND, r: RECT, show: bool) {
    unsafe {
        SetWindowPos(
            hwnd,
            0,
            r.left,
            r.top,
            r.w().max(0),
            r.h().max(0),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        if shown(hwnd) != show {
            ShowWindow(hwnd, if show { SW_SHOWNA } else { SW_HIDE });
        }
    }
}

fn fill_list(list: HWND, names: &[String], ids: &[u32], selected: Option<u32>) {
    unsafe {
        // Leave an unchanged list alone, so it keeps its scroll position.
        let same = SendMessageW(list, LB_GETCOUNT, 0, 0) == names.len() as isize
            && names.iter().enumerate().all(|(i, name)| {
                let len = SendMessageW(list, LB_GETTEXTLEN, i, 0).max(0) as usize;
                let mut buf = vec![0u16; len + 1];
                SendMessageW(list, LB_GETTEXT, i, buf.as_mut_ptr() as LPARAM);
                String::from_utf16_lossy(&buf[..len]) == *name
            });
        if !same {
            SendMessageW(list, LB_RESETCONTENT, 0, 0);
            for name in names {
                SendMessageW(list, LB_ADDSTRING, 0, wide(name).as_ptr() as LPARAM);
            }
        }
        if let Some(i) = selected.and_then(|s| ids.iter().position(|&i| i == s)) {
            SendMessageW(list, LB_SETCURSEL, i, 0);
        }
    }
}

/// Tracks the control and row under the mouse for the hover states.
unsafe extern "system" fn hover_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _id: usize,
    list: usize,
) -> LRESULT {
    let redraw = || unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
    match msg {
        WM_MOUSEMOVE => {
            let mut row = -1;
            if list != 0 {
                let hit = DefSubclassProc(hwnd, LB_ITEMFROMPOINT, 0, lp);
                if (hit >> 16) & 0xFFFF == 0 {
                    row = hit & 0xFFFF;
                }
            }
            let previous = HOVER_CONTROL.swap(hwnd, Ordering::Relaxed);
            if HOVER_ROW.swap(row, Ordering::Relaxed) != row || previous != hwnd {
                redraw();
                track_leave(hwnd);
            }
        }
        WM_MOUSELEAVE => {
            let _ = HOVER_CONTROL.compare_exchange(hwnd, 0, Ordering::Relaxed, Ordering::Relaxed);
            redraw();
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

/// Draws the placeholder of an empty search box. Windows' own cue banner is a
/// fixed grey that is hard to read on a dark box.
unsafe extern "system" fn hint_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    let result = DefSubclassProc(hwnd, msg, wp, lp);
    if (msg == WM_PAINT || msg == WM_PRINTCLIENT) && GetWindowTextLengthW(hwnd) == 0 {
        let dc = if msg == WM_PAINT {
            GetDC(hwnd)
        } else {
            wp as HDC
        };
        let mut r = RECT::default();
        GetClientRect(hwnd, &mut r);
        r.left += 2;
        let old = SelectObject(dc, SEARCH_FONT.load(Ordering::Relaxed));
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, MUTED_COLOR.load(Ordering::Relaxed) as u32);
        DrawTextW(
            dc,
            wide(SEARCH_HINT).as_ptr(),
            -1,
            &mut r,
            DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );
        SelectObject(dc, old);
        if msg == WM_PAINT {
            ReleaseDC(hwnd, dc);
        }
    }
    result
}

fn track_leave(hwnd: HWND) {
    let mut track = TRACKMOUSEEVENT {
        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: 2, // TME_LEAVE
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    unsafe { TrackMouseEvent(&mut track) };
}

/// Creates the controls in Tab order. Each list and the search box follow a
/// zero-sized label, which is where screen readers take their names from.
unsafe fn create_controls(hwnd: HWND, drives: usize) -> Controls {
    let instance = GetModuleHandleW(std::ptr::null());
    let make = |class: &str, text: &str, style: u32, id: i32| {
        CreateWindowExW(
            0,
            wide(class).as_ptr(),
            wide(text).as_ptr(),
            WS_CHILD | style,
            0,
            0,
            0,
            0,
            hwnd,
            id as HMENU,
            instance,
            std::ptr::null_mut(),
        )
    };
    let button = |text: &str, id: i32| {
        let h = make("BUTTON", text, WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW, id);
        SetWindowSubclass(h, hover_proc, 1, 0);
        h
    };
    let list = |name: &str, id: i32| {
        make("STATIC", name, WS_VISIBLE, 0);
        let style = WS_TABSTOP
            | WS_VSCROLL
            | LBS_NOTIFY
            | LBS_OWNERDRAWFIXED
            | LBS_HASSTRINGS
            | LBS_NOINTEGRALHEIGHT;
        let h = make("LISTBOX", "", style, id);
        SetWindowSubclass(h, hover_proc, 1, 1);
        h
    };
    let scan = button("Scan", ID_SCAN);
    let cancel = button("Cancel", ID_CANCEL);
    let up = button("Up", ID_UP);
    let choose = button("Choose folder…", ID_CHOOSE);
    let metric = button("Size: Logical", ID_METRIC);
    make("STATIC", SEARCH_HINT, WS_VISIBLE, 0);
    let search = make("EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL, ID_SEARCH);
    SetWindowSubclass(search, hint_proc, 1, 0);
    let mut tiles: Vec<HWND> = (0..drives)
        .map(|i| button("", ID_DRIVE + i as i32))
        .collect();
    tiles.push(button("Another folder…", ID_CHOOSE));
    let hero = button("Scan this folder", ID_HERO);
    let folders = list(FOLDERS_TITLE, ID_FOLDERS);
    let files = list(FILES_TITLE, ID_FILES);
    Controls {
        scan,
        cancel,
        up,
        choose,
        metric,
        search,
        tiles,
        hero,
        folders,
        files,
    }
}

/// The Windows folder picker. Called without the app locked, as it runs its
/// own message loop.
fn pick_folder(owner: HWND) -> Option<PathBuf> {
    let title = wide("Choose the folder to scan");
    let mut name = [0u16; 260];
    let mut info = BROWSEINFOW {
        hwndOwner: owner,
        pidlRoot: std::ptr::null(),
        pszDisplayName: name.as_mut_ptr(),
        lpszTitle: title.as_ptr(),
        ulFlags: 0x0001 | 0x0040, // file system folders only, resizable dialog
        lpfn: std::ptr::null(),
        lParam: 0,
        iImage: 0,
    };
    unsafe {
        let pidl = SHBrowseForFolderW(&mut info);
        if pidl.is_null() {
            return None;
        }
        let mut path = [0u16; 260];
        let ok = SHGetPathFromIDListW(pidl, path.as_mut_ptr());
        CoTaskMemFree(pidl.cast::<c_void>());
        let len = path.iter().position(|&c| c == 0).unwrap_or(0);
        (ok != 0 && len > 0).then(|| PathBuf::from(String::from_utf16_lossy(&path[..len])))
    }
}

/// Runs a change to the app state and redraws.
fn update(change: impl FnOnce(&mut App)) {
    if let Some(mut a) = app() {
        change(&mut a);
        a.sync();
    }
}

fn choose_folder(hwnd: HWND) {
    if app().is_none_or(|a| a.scan.is_some()) {
        return;
    }
    if let Some(path) = pick_folder(hwnd) {
        update(|a| {
            a.root = path;
            if a.has_tree() {
                a.start_scan();
            } else {
                a.status = "Press Scan to measure this folder.".into();
            }
        });
    }
}

fn command(hwnd: HWND, id: i32, code: u32) {
    const BN_DOUBLECLICKED: u32 = 5;
    let clicked = code == 0 || code == BN_DOUBLECLICKED;
    match id {
        ID_SEARCH => match code {
            EN_CHANGE => update(|a| a.filter = window_text(a.ctl.search)),
            EN_SETFOCUS | EN_KILLFOCUS => unsafe {
                InvalidateRect(hwnd, std::ptr::null(), 0);
            },
            _ => {}
        },
        ID_FOLDERS | ID_FILES => {
            if code != LBN_SELCHANGE && code != LBN_DBLCLK {
                return;
            }
            let Some(mut a) = app() else { return };
            let (list, ids) = if id == ID_FOLDERS {
                (a.ctl.folders, &a.folder_ids)
            } else {
                (a.ctl.files, &a.file_ids)
            };
            let index = unsafe { SendMessageW(list, LB_GETCURSEL, 0, 0) };
            let Some(&node) = usize::try_from(index).ok().and_then(|i| ids.get(i)) else {
                return;
            };
            a.selected = Some(node);
            if code == LBN_DBLCLK && id == ID_FOLDERS {
                a.navigate(node);
                a.sync();
            } else {
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
            }
        }
        ID_CHOOSE if clicked => choose_folder(hwnd),
        ID_SCAN if clicked => update(App::start_scan),
        ID_CANCEL if clicked => update(App::cancel_scan),
        ID_HERO if clicked => update(|a| {
            if a.scan.is_some() {
                a.cancel_scan();
            } else {
                a.start_scan();
            }
        }),
        ID_UP if clicked => update(App::up),
        ID_METRIC if clicked => update(App::next_metric),
        _ if id >= ID_DRIVE && clicked => update(|a| {
            if let Some(d) = a.drives.get((id - ID_DRIVE) as usize) {
                a.root = d.path.clone();
            }
        }),
        _ => {}
    }
}

/// Keyboard shortcuts, wherever the focus is. True when the key was used.
fn shortcut(hwnd: HWND, vk: usize) -> bool {
    let control = unsafe { GetKeyState(VK_CONTROL) } < 0;
    let focus = unsafe { GetFocus() };
    let id = unsafe { GetDlgCtrlID(focus) };
    let Some(search) = app().map(|a| a.ctl.search) else {
        return false;
    };
    match vk {
        VK_F5 => update(App::start_scan),
        VK_ESCAPE => {
            if app().is_some_and(|a| a.scan.is_some()) {
                update(App::cancel_scan);
            } else if focus == search {
                // Outside the lock: this sends EN_CHANGE straight back.
                unsafe { SetWindowTextW(search, wide("").as_ptr()) };
            }
        }
        0x46 if control => unsafe {
            // Ctrl+F
            SetFocus(search);
            SendMessageW(search, EM_SETSEL, 0, -1);
        },
        0x4F if control => choose_folder(hwnd), // Ctrl+O
        VK_BACK if focus != search => update(App::up),
        VK_RETURN if id == ID_FOLDERS => command(hwnd, ID_FOLDERS, LBN_DBLCLK),
        VK_RETURN if focus != 0 && focus != hwnd && focus != search && id != ID_FILES => unsafe {
            SendMessageW(focus, BM_CLICK, 0, 0);
        },
        _ => return false,
    }
    true
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    static LAST_FOCUS: AtomicIsize = AtomicIsize::new(0);
    let point = || {
        (
            (lp as usize & 0xFFFF) as i16 as i32,
            ((lp as usize >> 16) & 0xFFFF) as i16 as i32,
        )
    };
    match msg {
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if let Some(a) = app() {
                a.paint(hdc);
            }
            EndPaint(hwnd, &ps);
            0
        }
        // Used by `--render`, and lets a test harness capture the window with
        // PrintWindow when it is occluded.
        WM_PRINTCLIENT => {
            if let Some(a) = app() {
                a.paint(wp as HDC);
            }
            0
        }
        WM_SIZE => {
            update(|a| {
                let (w, h) = point();
                a.client = RECT::new(0, 0, w, h);
            });
            0
        }
        WM_GETMINMAXINFO => {
            let info = &mut *(lp as *mut MINMAXINFO);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let area = work_area();
            info.ptMinTrackSize.x = scale(880, dpi).min(area.w());
            info.ptMinTrackSize.y = scale(620, dpi).min(area.h());
            0
        }
        WM_DPICHANGED => {
            let r = *(lp as *const RECT);
            update(|a| a.set_dpi((wp & 0xFFFF) as u32));
            SetWindowPos(
                hwnd,
                0,
                r.left,
                r.top,
                r.w(),
                r.h(),
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            0
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED => {
            update(App::set_theme);
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_ACTIVATE if wp & 0xFFFF == 0 => {
            LAST_FOCUS.store(GetFocus(), Ordering::Relaxed);
            0
        }
        WM_SETFOCUS => {
            let last = LAST_FOCUS.swap(0, Ordering::Relaxed);
            if last != 0 && last != hwnd {
                SetFocus(last);
            }
            0
        }
        WM_TIMER => {
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_APP_DONE => {
            update(App::finish_scan);
            0
        }
        WM_COMMAND => {
            command(hwnd, (wp & 0xFFFF) as i32, ((wp >> 16) & 0xFFFF) as u32);
            0
        }
        WM_DRAWITEM => {
            if let Some(a) = app() {
                a.draw_item(&*(lp as *const DRAWITEMSTRUCT));
            }
            1
        }
        WM_CTLCOLOREDIT => {
            SetTextColor(wp as HDC, TEXT_COLOR.load(Ordering::Relaxed) as u32);
            SetBkColor(wp as HDC, CARD_COLOR.load(Ordering::Relaxed) as u32);
            BRUSH_CARD.load(Ordering::Relaxed)
        }
        WM_CTLCOLORLISTBOX => {
            // The folder list sits on the window, the file list on a card.
            if GetDlgCtrlID(lp) == ID_FILES {
                BRUSH_CARD.load(Ordering::Relaxed)
            } else {
                BRUSH_WINDOW.load(Ordering::Relaxed)
            }
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let (x, y) = point();
            if let Some(mut a) = app() {
                let folder = a.current;
                a.click(x, y, msg == WM_LBUTTONDBLCLK);
                // Rebuild only after drilling in; selecting just repaints.
                if a.current != folder {
                    a.sync();
                } else {
                    a.show_selection();
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = point();
            if let Some(mut a) = app() {
                a.mouse_move(x, y);
                if a.hover.is_some() {
                    track_leave(hwnd);
                }
            }
            0
        }
        WM_MOUSELEAVE => {
            if let Some(mut a) = app() {
                a.mouse_move(-1, -1);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn work_area() -> RECT {
    let mut r = RECT::new(0, 0, 1920, 1040);
    const SPI_GETWORKAREA: u32 = 0x0030;
    unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut r).cast(), 0) };
    r
}

// --- Start --------------------------------------------------------------------

struct Options {
    root: Option<PathBuf>,
    render: Option<PathBuf>,
    auto_scan: bool,
    exit_after_scan: bool,
    /// `--render` only: scale, theme, size at 96 DPI and a control to focus.
    dpi: u32,
    theme: Option<ThemeKind>,
    size: (i32, i32),
    focus: Option<i32>,
}

impl Options {
    fn parse(args: impl Iterator<Item = String>) -> Options {
        let mut o = Options {
            root: None,
            render: None,
            auto_scan: false,
            exit_after_scan: false,
            dpi: 96,
            theme: None,
            size: (1264, 781),
            focus: None,
        };
        let mut args = args.peekable();
        while let Some(arg) = args.next() {
            let mut value = || args.next_if(|v| !v.starts_with("--"));
            match arg.as_str() {
                "--render" => o.render = value().map(PathBuf::from),
                "--dpi" => o.dpi = value().and_then(|v| v.parse().ok()).unwrap_or(96),
                "--focus" => o.focus = value().and_then(|v| v.parse().ok()),
                "--theme" => {
                    o.theme = value().and_then(|v| match v.as_str() {
                        "light" => Some(ThemeKind::Light),
                        "dark" => Some(ThemeKind::Dark),
                        "contrast" => Some(ThemeKind::Contrast),
                        _ => None,
                    })
                }
                "--size" => {
                    if let Some(size) = value().and_then(|v| {
                        let (w, h) = v.split_once('x')?;
                        Some((w.parse().ok()?, h.parse().ok()?))
                    }) {
                        o.size = size;
                    }
                }
                "--auto-scan" => o.auto_scan = true,
                "--exit-after-scan" => o.exit_after_scan = true,
                other if !other.starts_with("--") => o.root = Some(PathBuf::from(other)),
                _ => {}
            }
        }
        o
    }
}

/// Makes the window, its controls and the app state. Not shown yet.
unsafe fn create(o: &Options, dpi: u32, size: (i32, i32), drives: Vec<Drive>) -> Option<HWND> {
    let instance = GetModuleHandleW(std::ptr::null());
    let class = wide("LyfeStoragePrototype");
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
        return None;
    }
    let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
    let mut frame = RECT::new(0, 0, size.0, size.1);
    AdjustWindowRectExForDpi(&mut frame, style, 0, 0, dpi);
    let hwnd = CreateWindowExW(
        0,
        class.as_ptr(),
        wide("Storage").as_ptr(),
        style,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        frame.w(),
        frame.h(),
        0,
        0,
        instance,
        std::ptr::null_mut(),
    );
    if hwnd == 0 {
        return None;
    }
    let ctl = create_controls(hwnd, drives.len());
    let mut a = App {
        hwnd,
        ctl,
        dpi,
        theme: Theme::new(ThemeKind::Light),
        forced: o.theme,
        fonts: Fonts::new(dpi),
        root: o
            .root
            .clone()
            .unwrap_or_else(|| PathBuf::from(r"C:\Program Files")),
        cache: cache_path(),
        drives,
        engine: StorageEngine::new(),
        current: 0,
        metric: Metric::Logical,
        filter: String::new(),
        hover: None,
        selected: None,
        scan: None,
        scan_started: Instant::now(),
        exit_after_scan: o.exit_after_scan,
        status: String::new(),
        client: RECT::default(),
        layout: Layout::default(),
        cells: Vec::new(),
        folder_ids: Vec::new(),
        file_ids: Vec::new(),
    };
    a.set_theme();
    a.set_dpi(dpi);
    a.load_cache(o.root.is_some());
    GetClientRect(hwnd, &mut a.client);
    APP.set(Mutex::new(a)).ok()?;
    update(|_| {});
    Some(hwnd)
}

fn main() {
    let o = Options::parse(std::env::args().skip(1));
    unsafe {
        // Per-monitor, version 2: Windows must not stretch a blurry bitmap.
        SetProcessDpiAwarenessContext(-4);
        SetErrorMode(1); // no "insert a disk" box for empty drives
    }
    if let Some(out) = &o.render {
        if let Err(e) = render(&o, out) {
            eprintln!("render failed: {e}");
            std::process::exit(1);
        }
        println!("rendered {}", out.display());
        return;
    }
    unsafe {
        OleInitialize(std::ptr::null());
        let dpi = GetDpiForSystem().max(96);
        let area = work_area();
        let size = (
            scale(1200, dpi).min(area.w() - scale(32, dpi)),
            scale(780, dpi).min(area.h() - scale(48, dpi)),
        );
        let Some(hwnd) = create(&o, dpi, size, drives()) else {
            MessageBoxW(
                0,
                wide("Storage could not open its window.").as_ptr(),
                wide("Storage").as_ptr(),
                MB_ICONERROR,
            );
            return;
        };
        // The window may have opened on a monitor with another scale.
        update(|a| a.set_dpi(GetDpiForWindow(a.hwnd)));
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        let first = app().map(|a| {
            if a.has_tree() {
                a.ctl.folders
            } else {
                a.ctl.hero
            }
        });
        if let Some(first) = first {
            SetFocus(first);
        }
        if o.auto_scan {
            update(App::start_scan);
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            if msg.message == WM_KEYDOWN && shortcut(hwnd, msg.wParam) {
                continue;
            }
            if IsDialogMessageW(hwnd, &mut msg) != 0 {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Draws the real window on a private desktop nobody sees, and saves it. The
/// drives shown are samples.
fn render(o: &Options, out: &Path) -> std::io::Result<()> {
    let fail = |what: &str| Err(std::io::Error::other(what.to_string()));
    let dpi = o.dpi.clamp(96, 384);
    let (w, h) = (scale(o.size.0, dpi), scale(o.size.1, dpi));
    unsafe {
        const GENERIC_ALL: u32 = 0x1000_0000;
        let desktop = CreateDesktopW(
            wide("StorageRender").as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            GENERIC_ALL,
            std::ptr::null(),
        );
        // Never fall back to the desktop in use.
        if desktop == 0 || SetThreadDesktop(desktop) == 0 {
            return fail("no private desktop");
        }
        let Some(hwnd) = create(o, dpi, (w, h), sample_drives()) else {
            return fail("no window");
        };
        ShowWindow(hwnd, SW_SHOWNA);
        // The private desktop may be smaller than the picture asked for.
        let mut frame = RECT::new(0, 0, w, h);
        AdjustWindowRectExForDpi(&mut frame, WS_OVERLAPPEDWINDOW, 0, 0, dpi);
        SetWindowPos(
            hwnd,
            0,
            0,
            0,
            frame.w(),
            frame.h(),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        if let Some(id) = o.focus {
            let target = app().map(|a| match id {
                ID_FOLDERS => a.ctl.folders,
                ID_SEARCH => a.ctl.search,
                ID_HERO => a.ctl.hero,
                _ => a.ctl.scan,
            });
            if let Some(target) = target {
                // Show focus rings, as after a first key press.
                const WM_UPDATEUISTATE: u32 = 0x0128;
                const CLEAR_HIDEFOCUS: usize = 0x0001_0002;
                SendMessageW(hwnd, WM_UPDATEUISTATE, CLEAR_HIDEFOCUS, 0);
                SetFocus(target);
                if id == ID_FOLDERS {
                    SendMessageW(target, LB_SETCURSEL, 1, 0);
                    command(hwnd, ID_FOLDERS, LBN_SELCHANGE);
                }
            }
        }
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, 0, 0, 0, 1) != 0 {
            DispatchMessageW(&msg);
        }
        let mut client = RECT::default();
        GetClientRect(hwnd, &mut client);
        let Some(mut canvas) = Canvas::new(client.w(), client.h()) else {
            return fail("no bitmap");
        };
        const PW_CLIENTONLY: u32 = 1;
        if PrintWindow(hwnd, canvas.dc, PW_CLIENTONLY) == 0 {
            return fail("PrintWindow failed");
        }
        write_bmp(out, client.w(), client.h(), canvas.pixels())
    }
}

fn write_bmp(path: &Path, w: i32, h: i32, pixels: &[u32]) -> std::io::Result<()> {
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
    for p in pixels {
        f.write_all(&(p | 0xFF00_0000).to_le_bytes())?; // GDI leaves alpha at 0
    }
    f.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The old window clipped its headings and status bar. Every text area must
    /// hold its font at every scale, inside the window.
    #[test]
    fn nothing_is_clipped_at_any_scale() {
        for dpi in [96, 120, 144, 192, 288] {
            let s = |v| scale(v, dpi);
            for (w, h) in [(s(880), s(620)), (s(1264), s(781))] {
                let l = Layout::new(w, h, dpi);
                for (name, r, font) in [
                    ("status", l.status, 12),
                    ("crumb", l.crumb, 14),
                    ("columns", l.columns, 12),
                    ("search", l.search, 14),
                ] {
                    assert!(r.h() >= s(font * 3 / 2), "{name} at {dpi}");
                    assert!(r.left >= 0 && r.right <= w && r.bottom <= h, "{name}");
                }
                assert!(l.files.h() >= s(34 * 3), "three files at {dpi}");
                assert!(l.treemap.h() >= s(160), "treemap at {dpi}");
                assert!(l.map_card.bottom <= l.files_card.top);
                assert!(l.folders.right <= l.map_card.left);
                let welcome = Welcome::new(l.empty, 6, dpi);
                assert!(welcome.action.bottom <= l.empty.bottom, "welcome at {dpi}");
                assert!(welcome.icon.top >= l.empty.top);
                let [a, b, c] = file_columns(l.files.w(), dpi);
                assert!(a.0 < a.1 && a.1 <= b.0 && b.0 < b.1 && b.1 <= c.0 && c.0 < c.1);
            }
        }
    }

    #[test]
    fn text_is_readable_on_every_surface() {
        for kind in [ThemeKind::Light, ThemeKind::Dark, ThemeKind::Contrast] {
            let t = Theme::new(kind);
            let check = |a, b| {
                let ratio = palette::contrast_ratio(a, b);
                assert!(ratio >= 4.5, "{kind:?}: {a:06x} on {b:06x} is {ratio:.2}");
            };
            for surface in [t.window, t.card, t.hover, t.pressed] {
                check(t.text, surface);
            }
            check(t.muted, t.window);
            check(t.muted, t.card);
            check(t.on_accent, t.accent);
            check(t.selection_text, t.selection);
            for tile in t.tiles {
                check(t.text, tile);
                check(t.text, mix(tile, t.card, 0.55));
            }
        }
    }

    #[test]
    fn sizes_and_counts_read_well() {
        assert_eq!(fmt_size(0), "0 B");
        assert_eq!(fmt_size(1536), "1.5 KB");
        assert_eq!(fmt_count(1234567), "1,234,567");
        assert_eq!(plural(1, "file"), "1 file");
        assert_eq!(plural(2, "folder"), "2 folders");
    }

    #[test]
    fn options_keep_the_old_flags() {
        let args = [
            r"D:\x",
            "--auto-scan",
            "--exit-after-scan",
            "--render",
            "a.bmp",
            "--dpi",
            "144",
        ];
        let o = Options::parse(args.into_iter().map(String::from));
        assert_eq!(o.root, Some(PathBuf::from(r"D:\x")));
        assert!(o.auto_scan && o.exit_after_scan);
        assert_eq!(o.render, Some(PathBuf::from("a.bmp")));
        assert_eq!(o.dpi, 144);
    }
}
