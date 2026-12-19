//! Storage treemap prototype: a small, dependency-free Win32/GDI front end for
//! the `lyfe-storage` engine.
//!
//! Features: interactive treemap with drill-down, folder list, largest files,
//! logical/allocated/physical metric switch, search filter, background scan
//! with progress and cancellation, and cached folder sizes loaded at startup.

mod win32;

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use lyfe_storage::engine::{ScanSummary, StorageEngine};
use lyfe_storage::model::{Metric, Tree};
use lyfe_storage::treemap::{squarify, Rect};
use lyfe_storage::walk::Progress;
use win32::*;

const PAPER: u32 = rgb(0xF5, 0xF5, 0xF2);
const INK: u32 = rgb(0x17, 0x17, 0x1B);
const COBALT: u32 = rgb(0x18, 0x45, 0xF5);
const SKY: u32 = rgb(0xA6, 0xC9, 0xF5);
const LILAC: u32 = rgb(0xC4, 0xB5, 0xED);
const WHITE: u32 = rgb(0xFF, 0xFF, 0xFF);
const MUTED: u32 = rgb(0x6B, 0x6B, 0x72);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Scan,
    Cancel,
    Up,
    Metric,
}

struct Layout {
    toolbar: RECT,
    left: RECT,
    crumb: RECT,
    treemap: RECT,
    files: RECT,
    status: RECT,
}

impl Layout {
    fn new(w: i32, h: i32) -> Layout {
        let toolbar = RECT::new(0, 0, w, 44);
        let status = RECT::new(0, (h - 26).max(0), w, 26);
        let files = RECT::new(0, (status.top - 124).max(toolbar.bottom), w, 124);
        let left = RECT::new(0, toolbar.bottom, 264, (files.top - toolbar.bottom).max(0));
        let right = RECT::new(
            264,
            toolbar.bottom,
            (w - 264).max(0),
            (files.top - toolbar.bottom).max(0),
        );
        let crumb = RECT::new(right.left, right.top, right.w(), 26);
        let treemap = RECT::new(
            right.left,
            right.top + 26,
            right.w(),
            (right.h() - 26).max(0),
        );
        Layout {
            toolbar,
            left,
            crumb,
            treemap,
            files,
            status,
        }
    }
}

struct Cell {
    id: u32,
    rect: RECT,
    is_dir: bool,
}

struct ScanShared {
    cancel: Arc<AtomicBool>,
    progress: Arc<Progress>,
    result: Mutex<Option<(StorageEngine, ScanSummary)>>,
}

struct App {
    hwnd: HWND,
    edit: HWND,
    root: PathBuf,
    cache: PathBuf,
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
    buttons: Vec<(Action, RECT, String)>,
    folder_rows: Vec<(u32, RECT)>,
    file_rows: Vec<(u32, RECT)>,
    cells: Vec<Cell>,
}

static APP: OnceLock<Mutex<App>> = OnceLock::new();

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

fn metric_name(m: Metric) -> &'static str {
    match m {
        Metric::Logical => "Logical",
        Metric::Allocated => "Allocated",
        Metric::Physical => "Physical",
    }
}

fn metric_value(tree: &Tree, id: u32, m: Metric) -> u64 {
    tree.weight(id, m)
}

fn fnv1a(s: &str) -> u32 {
    let mut h = 0x811C_9DC5u32;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

fn cell_color(name: &str, is_dir: bool) -> u32 {
    if is_dir {
        return mix(SKY, PAPER, 0.35);
    }
    let ext = std::path::Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let base = match fnv1a(&ext) % 3 {
        0 => COBALT,
        1 => LILAC,
        _ => SKY,
    };
    mix(base, PAPER, 0.70)
}

struct Gdi {
    hdc: HDC,
    brushes: HashMap<u32, HBRUSH>,
}

impl Gdi {
    fn new(hdc: HDC) -> Gdi {
        Gdi {
            hdc,
            brushes: HashMap::new(),
        }
    }

    fn brush(&mut self, color: u32) -> HBRUSH {
        *self
            .brushes
            .entry(color)
            .or_insert_with(|| unsafe { CreateSolidBrush(color) })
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
}

impl Drop for Gdi {
    fn drop(&mut self) {
        for (_, b) in self.brushes.drain() {
            unsafe {
                DeleteObject(b);
            }
        }
    }
}

impl App {
    fn new(hwnd: HWND, edit: HWND, root: PathBuf) -> App {
        let cache = cache_path();
        let mut engine = StorageEngine::new();
        let mut status = String::from("No scan yet - press Scan");
        if cache.exists() {
            match engine.load_cache(&cache) {
                Ok(()) => status = format!("Loaded cached scan: {}", cache.display()),
                Err(e) => status = format!("Cache unreadable: {e}"),
            }
        }
        let now = Instant::now();
        App {
            hwnd,
            edit,
            root,
            cache,
            engine,
            current: 0,
            metric: Metric::Logical,
            filter: String::new(),
            hover: None,
            selected: None,
            scan: None,
            scan_started: now,
            exit_after_scan: false,
            status,
            client: RECT::default(),
            layout: Layout::new(1, 1),
            buttons: Vec::new(),
            folder_rows: Vec::new(),
            file_rows: Vec::new(),
            cells: Vec::new(),
        }
    }

    fn is_scanning(&self) -> bool {
        self.scan.is_some()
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
                engine.stamp_journal(&root);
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
        self.status = format!("Scanning {} …", self.root.display());
    }

    fn cancel_scan(&mut self) {
        if let Some(s) = &self.scan {
            s.cancel.store(true, Ordering::Relaxed);
            self.status = "Cancelling …".to_string();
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
            self.status = if summary.cancelled {
                format!(
                    "Cancelled after {:.1}s (partial results kept)",
                    summary.elapsed.as_secs_f64()
                )
            } else {
                format!(
                    "Scanned {} entries in {:.2}s (walk {:.2}s, tree {:.2}s, index {:.2}s)",
                    summary.entries,
                    summary.elapsed.as_secs_f64(),
                    summary.walk.as_secs_f64(),
                    summary.assemble.as_secs_f64(),
                    summary.index.as_secs_f64()
                )
            };
        }
        self.relayout(self.client.right, self.client.bottom);
        if self.exit_after_scan {
            unsafe {
                PostMessageW(self.hwnd, 0x0010 /* WM_CLOSE */, 0, 0);
            }
        }
    }

    fn up(&mut self) {
        if let Some(tree) = self.engine.tree() {
            if let Some(p) = tree.parent(self.current) {
                self.navigate(p);
            }
        }
    }

    fn navigate(&mut self, id: u32) {
        self.current = id;
        self.selected = None;
        self.hover = None;
        self.relayout(self.client.right, self.client.bottom);
    }

    fn update_filter(&mut self) {
        let mut buf = [0u16; 256];
        let n = unsafe { GetWindowTextW(self.edit, buf.as_mut_ptr(), buf.len() as i32) };
        self.filter = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        self.relayout(self.client.right, self.client.bottom);
    }

    fn relayout(&mut self, w: i32, h: i32) {
        let w = w.max(1);
        let h = h.max(1);
        self.client = RECT::new(0, 0, w, h);
        self.layout = Layout::new(w, h);
        let l = &self.layout;
        unsafe {
            MoveWindow(self.edit, l.toolbar.right - 244, 10, 234, 24, 1);
        }
        // toolbar buttons
        let mut buttons = Vec::new();
        let mut x = 10;
        let labels: [(Action, String); 4] = [
            (Action::Scan, "Scan".into()),
            (Action::Cancel, "Cancel".into()),
            (Action::Up, "Up".into()),
            (
                Action::Metric,
                format!("Size: {}", metric_name(self.metric)),
            ),
        ];
        for (action, label) in labels {
            let bw = match action {
                Action::Scan => 64,
                Action::Cancel => 70,
                Action::Up => 52,
                Action::Metric => 132,
            };
            buttons.push((action, RECT::new(x, 8, bw, 28), label));
            x += bw + 8;
        }
        self.buttons = buttons;

        self.folder_rows.clear();
        self.file_rows.clear();
        self.cells.clear();
        let Some(tree) = self.engine.tree() else {
            return;
        };
        if self.current as usize >= tree.len() {
            self.current = 0;
        }
        let cur = self.current;
        let filter = self.filter.to_lowercase();
        let matches = |id: u32| filter.is_empty() || tree.name(id).to_lowercase().contains(&filter);

        // Folder list.
        let mut dirs: Vec<u32> = tree
            .children(cur)
            .filter(|&c| tree.is_dir(c) && matches(c))
            .collect();
        dirs.sort_unstable_by(|&a, &b| {
            metric_value(tree, b, self.metric)
                .cmp(&metric_value(tree, a, self.metric))
                .then_with(|| tree.name(a).cmp(&tree.name(b)))
        });
        let mut y = self.layout.left.top + 30;
        for id in dirs {
            if y + 24 > self.layout.left.bottom - 6 {
                break;
            }
            self.folder_rows.push((
                id,
                RECT::new(self.layout.left.left + 6, y, self.layout.left.w() - 12, 24),
            ));
            y += 24;
        }

        // Treemap.
        let mut kids: Vec<u32> = tree.children(cur).filter(|&c| matches(c)).collect();
        kids.sort_unstable_by(|&a, &b| {
            metric_value(tree, b, self.metric).cmp(&metric_value(tree, a, self.metric))
        });
        let area = self.layout.treemap.inset(6);
        if kids.len() > 1500 {
            kids.truncate(1500);
        }
        let weights: Vec<u64> = kids
            .iter()
            .map(|&k| metric_value(tree, k, self.metric).max(1))
            .collect();
        let rects = squarify(
            &weights,
            Rect::new(
                area.left as f32,
                area.top as f32,
                area.w().max(0) as f32,
                area.h().max(0) as f32,
            ),
        );
        for (k, r) in kids.iter().zip(rects) {
            if r.w >= 3.0 && r.h >= 3.0 {
                self.cells.push(Cell {
                    id: *k,
                    rect: RECT::new(
                        r.x.round() as i32,
                        r.y.round() as i32,
                        r.w.round() as i32,
                        r.h.round() as i32,
                    ),
                    is_dir: tree.is_dir(*k),
                });
            }
        }

        // Largest files in the current subtree.
        let top = tree.top_files(cur, 7, self.metric);
        let mut fy = self.layout.files.top + 28;
        for id in top {
            if fy + 20 > self.layout.files.bottom - 4 {
                break;
            }
            self.file_rows.push((
                id,
                RECT::new(
                    self.layout.files.left + 8,
                    fy,
                    self.layout.files.w() - 16,
                    20,
                ),
            ));
            fy += 20;
        }
    }

    fn click(&mut self, x: i32, y: i32, double: bool) {
        let action = self
            .buttons
            .iter()
            .find(|(_, r, _)| r.contains(x, y))
            .map(|(a, _, _)| *a);
        if let Some(a) = action {
            match a {
                Action::Scan => self.start_scan(),
                Action::Cancel => self.cancel_scan(),
                Action::Up => self.up(),
                Action::Metric => {
                    self.metric = match self.metric {
                        Metric::Logical => Metric::Allocated,
                        Metric::Allocated => Metric::Physical,
                        Metric::Physical => Metric::Logical,
                    };
                    self.relayout(self.client.right, self.client.bottom);
                }
            }
            unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
            return;
        }
        if let Some(&(id, _)) = self.folder_rows.iter().find(|(_, r)| r.contains(x, y)) {
            self.selected = Some(id);
            if double {
                self.navigate(id);
            }
            unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
            return;
        }
        if let Some(cell) = self.cells.iter().find(|c| c.rect.contains(x, y)) {
            self.selected = Some(cell.id);
            if double && cell.is_dir {
                self.navigate(cell.id);
            }
            unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
        }
    }

    fn mouse_move(&mut self, x: i32, y: i32) {
        let hover = self
            .cells
            .iter()
            .find(|c| c.rect.contains(x, y))
            .map(|c| c.id)
            .or_else(|| {
                self.folder_rows
                    .iter()
                    .find(|(_, r)| r.contains(x, y))
                    .map(|(id, _)| *id)
            });
        if hover != self.hover {
            self.hover = hover;
            unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
        }
    }

    fn key(&mut self, vk: usize) {
        match vk {
            VK_BACK => self.up(),
            VK_F5 => self.start_scan(),
            VK_ESCAPE => self.cancel_scan(),
            _ => return,
        }
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
    }

    fn fonts(&self) -> [HFONT; 3] {
        // Created once per paint call: GDI font creation is cheap and this keeps
        // ownership trivial. Sizes are pixels (negative height).
        let face = wide("Segoe UI");
        unsafe {
            [
                CreateFontW(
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
                    face.as_ptr(),
                ),
                CreateFontW(
                    -17,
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
                CreateFontW(
                    -22,
                    0,
                    0,
                    0,
                    FW_BOLD,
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
            ]
        }
    }

    fn paint(&mut self, hdc: HDC) {
        let w = self.client.w().max(1);
        let h = self.client.h().max(1);
        let mem = unsafe { CreateCompatibleDC(hdc) };
        let bmp = unsafe { CreateCompatibleBitmap(hdc, w, h) };
        let old = unsafe { SelectObject(mem, bmp) };
        let fonts = self.fonts();
        {
            let mut g = Gdi::new(mem);
            self.draw(&mut g, fonts);
        }
        unsafe {
            BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteObject(bmp);
            DeleteDC(mem);
            for f in fonts {
                DeleteObject(f);
            }
        }
    }

    fn draw(&mut self, g: &mut Gdi, fonts: [HFONT; 3]) {
        let [small, body, title] = fonts;
        let l = &self.layout;
        g.fill(self.client, PAPER);
        // toolbar
        g.fill(l.toolbar, PAPER);
        g.fill(
            RECT::new(l.toolbar.left, l.toolbar.bottom - 1, l.toolbar.w(), 1),
            INK,
        );
        // left panel
        g.fill(l.left, mix(PAPER, SKY, 0.18));
        g.fill(
            RECT::new(l.left.right - 1, l.left.top, 1, l.left.h()),
            mix(INK, PAPER, 0.75),
        );
        // files panel
        g.fill(l.files, WHITE);
        g.fill(
            RECT::new(l.files.left, l.files.top, l.files.w(), 1),
            mix(INK, PAPER, 0.75),
        );
        // status
        g.fill(l.status, COBALT);

        // breadcrumb
        if let Some(tree) = self.engine.tree() {
            let crumb = tree.path(self.current).display().to_string();
            g.text(
                l.crumb.inset(8),
                &crumb,
                body,
                INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }

        // treemap cells
        let selected = self.selected;
        let hover = self.hover;
        for cell in &self.cells {
            let name = self
                .engine
                .tree()
                .map(|t| t.name(cell.id))
                .unwrap_or_default();
            let color = cell_color(&name, cell.is_dir);
            g.fill(cell.rect, color);
            if selected == Some(cell.id) {
                g.frame(cell.rect, COBALT);
                g.frame(cell.rect.inset(1), COBALT);
            } else if hover == Some(cell.id) {
                g.frame(cell.rect, INK);
            } else {
                g.frame(cell.rect, mix(INK, PAPER, 0.55));
            }
            if cell.rect.w() > 56 && cell.rect.h() > 18 {
                let inner = cell.rect.inset(4);
                g.text(
                    inner,
                    &name,
                    small,
                    INK,
                    DT_LEFT | DT_TOP | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                );
            }
            if cell.rect.w() > 56 && cell.rect.h() > 34 {
                if let Some(tree) = self.engine.tree() {
                    let size = fmt_size(metric_value(tree, cell.id, self.metric));
                    g.text(
                        RECT::new(
                            cell.rect.left + 4,
                            cell.rect.top + 17,
                            cell.rect.w() - 8,
                            16,
                        ),
                        &size,
                        small,
                        MUTED,
                        DT_LEFT | DT_TOP | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                    );
                }
            }
        }

        // toolbar buttons
        for (action, r, label) in &self.buttons {
            let enabled = match action {
                Action::Cancel => self.is_scanning(),
                Action::Scan => !self.is_scanning(),
                _ => true,
            };
            let bg = if *action == Action::Metric {
                SKY
            } else {
                PAPER
            };
            g.fill(*r, bg);
            g.frame(*r, if enabled { INK } else { mix(INK, PAPER, 0.65) });
            g.text(
                *r,
                label,
                body,
                if enabled { INK } else { MUTED },
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
        if self.edit == 0 {
            // Headless render: stand in for the child EDIT control.
            let r = RECT::new(l.toolbar.right - 244, 10, 234, 24);
            g.fill(r, WHITE);
            g.frame(r, mix(INK, PAPER, 0.5));
            g.text(
                r.inset(4),
                "Search current folder",
                small,
                MUTED,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }

        // left folder list
        g.text(
            RECT::new(l.left.left + 8, l.left.top + 6, l.left.w() - 16, 20),
            "Folders",
            title,
            INK,
            DT_LEFT | DT_TOP | DT_SINGLELINE | DT_NOPREFIX,
        );
        if self.folder_rows.is_empty() {
            g.text(
                RECT::new(l.left.left + 8, l.left.top + 34, l.left.w() - 16, 20),
                "No subfolders",
                small,
                MUTED,
                DT_LEFT | DT_TOP | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
        for (id, r) in &self.folder_rows {
            if self.hover == Some(*id) || self.selected == Some(*id) {
                g.fill(*r, mix(SKY, PAPER, 0.35));
            }
            if let Some(tree) = self.engine.tree() {
                let size = fmt_size(metric_value(tree, *id, self.metric));
                g.text(
                    RECT::new(r.left + 4, r.top, r.w() - 100, r.h()),
                    &tree.name(*id),
                    small,
                    INK,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                );
                g.text(
                    RECT::new(r.right - 96, r.top, 92, r.h()),
                    &size,
                    small,
                    MUTED,
                    DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
            }
        }

        // largest files
        g.text(
            RECT::new(l.files.left + 8, l.files.top + 6, l.files.w() - 16, 20),
            "Largest files in this folder",
            title,
            INK,
            DT_LEFT | DT_TOP | DT_SINGLELINE | DT_NOPREFIX,
        );
        for (id, r) in &self.file_rows {
            if let Some(tree) = self.engine.tree() {
                let size = fmt_size(metric_value(tree, *id, self.metric));
                g.text(
                    RECT::new(r.left, r.top, r.w() - 110, r.h()),
                    &tree.path(*id).display().to_string(),
                    small,
                    INK,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                );
                g.text(
                    RECT::new(r.right - 104, r.top, 100, r.h()),
                    &size,
                    small,
                    MUTED,
                    DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
            }
        }

        // status bar
        let text = if let Some(scan) = &self.scan {
            let entries = scan.progress.entries.load(Ordering::Relaxed);
            let bytes = scan.progress.bytes.load(Ordering::Relaxed);
            format!(
                "Scanning · {entries} entries · {} · {:.1}s",
                fmt_size(bytes),
                self.scan_started.elapsed().as_secs_f64()
            )
        } else {
            self.status.clone()
        };
        g.text(
            l.status.inset(8),
            &text,
            small,
            PAPER,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        if let Some(tree) = self.engine.tree() {
            let right = format!(
                "{} nodes · {} folders · {} files · {} MiB tree",
                tree.len(),
                tree.dirs(0),
                tree.files(0),
                tree.memory() / (1 << 20)
            );
            g.text(
                l.status.inset(8),
                &right,
                small,
                PAPER,
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_DESTROY => {
            PostQuitMessage(0);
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
        // Lets a test harness capture the window with PrintWindow even when it
        // is occluded or the desktop is not visible.
        WM_PRINTCLIENT => {
            if let Some(app) = APP.get() {
                let mut a = app.lock().unwrap();
                a.paint(wp as HDC);
            }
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
        WM_TIMER => {
            unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
            0
        }
        WM_APP_DONE => {
            if let Some(app) = APP.get() {
                let mut a = app.lock().unwrap();
                a.finish_scan();
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
            }
            0
        }
        WM_COMMAND => {
            let id = (wp & 0xFFFF) as i32;
            let code = ((wp >> 16) & 0xFFFF) as u32;
            if id == EDIT_ID && code == EN_CHANGE {
                if let Some(app) = APP.get() {
                    let mut a = app.lock().unwrap();
                    a.update_filter();
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                }
            }
            0
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            if let Some(app) = APP.get() {
                let x = (lp as usize & 0xFFFF) as i16 as i32;
                let y = ((lp as usize >> 16) & 0xFFFF) as i16 as i32;
                let mut a = app.lock().unwrap();
                a.click(x, y, msg == WM_LBUTTONDBLCLK);
            }
            0
        }
        WM_MOUSEMOVE => {
            if let Some(app) = APP.get() {
                let x = (lp as usize & 0xFFFF) as i16 as i32;
                let y = ((lp as usize >> 16) & 0xFFFF) as i16 as i32;
                let mut a = app.lock().unwrap();
                a.mouse_move(x, y);
            }
            0
        }
        WM_KEYDOWN => {
            if let Some(app) = APP.get() {
                let mut a = app.lock().unwrap();
                a.key(wp);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut root = PathBuf::from(r"C:\Program Files");
    let mut render: Option<PathBuf> = None;
    let mut auto_scan = false;
    let mut exit_after_scan = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--render" if i + 1 < args.len() => {
                render = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--auto-scan" => {
                auto_scan = true;
                i += 1;
            }
            "--exit-after-scan" => {
                exit_after_scan = true;
                i += 1;
            }
            other if !other.starts_with("--") => {
                root = PathBuf::from(other);
                i += 1;
            }
            _ => i += 1,
        }
    }
    if let Some(out) = render {
        let mut app = App::new(0, 0, root);
        app.relayout(1264, 781);
        match render_to_bmp(&mut app, &out, 1264, 781) {
            Ok(()) => println!("rendered {}", out.display()),
            Err(e) => eprintln!("render failed: {e}"),
        }
        return;
    }
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let class = wide("LyfeStoragePrototype");
        let title = wide("Storage - LyfeOS");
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
                wide("Storage").as_ptr(),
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
            1280,
            820,
            0,
            0,
            instance,
            std::ptr::null_mut(),
        );
        if hwnd == 0 {
            MessageBoxW(
                0,
                wide("CreateWindowExW failed").as_ptr(),
                wide("Storage").as_ptr(),
                MB_ICONERROR,
            );
            return;
        }
        let edit_class = wide("EDIT");
        let edit = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            edit_class.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL,
            10,
            10,
            200,
            24,
            hwnd,
            EDIT_ID as HMENU,
            instance,
            std::ptr::null_mut(),
        );
        let cue = wide("Search current folder");
        SendMessageW(edit, EM_SETCUEBANNER, 1, cue.as_ptr() as LPARAM);
        let mut app = App::new(hwnd, edit, root);
        app.exit_after_scan = exit_after_scan;
        let mut client = RECT::default();
        GetClientRect(hwnd, &mut client);
        app.relayout(client.right, client.bottom);
        let _ = APP.set(Mutex::new(app));
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        if auto_scan {
            if let Some(app) = APP.get() {
                app.lock().unwrap().start_scan();
            }
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Renders the UI into a 32-bit DIB and writes it as a BMP (no window needed).
fn render_to_bmp(app: &mut App, path: &Path, w: i32, h: i32) -> std::io::Result<()> {
    unsafe {
        let screen = GetDC(0);
        let mem = CreateCompatibleDC(screen);
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h; // top-down rows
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
            let fonts = app.fonts();
            app.draw(&mut g, fonts);
            for f in fonts {
                DeleteObject(f);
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
            row[x * 4 + 3] = 255; // GDI leaves alpha at 0; make the BMP opaque
        }
        f.write_all(&row)?;
    }
    f.flush()
}
