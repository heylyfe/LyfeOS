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

use std::collections::HashSet;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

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
const WM_CLOSE: u32 = 0x0010;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ViewMode {
    Details,
    Treemap,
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

struct Pane {
    path: PathBuf,
    entries: Vec<Entry>,
    groups: Vec<(DateGroup, usize, usize)>,
    selected: Option<usize>,
    scroll: usize,
    history: Vec<PathBuf>,
    hist_pos: usize,
}

impl Pane {
    fn new(path: PathBuf) -> Pane {
        Pane {
            path: path.clone(),
            entries: Vec::new(),
            groups: Vec::new(),
            selected: None,
            scroll: 0,
            history: vec![path],
            hist_pos: 0,
        }
    }
}

struct Tab {
    panes: [Pane; 2],
    active: usize,
    dual: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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
    NewFolder,
    Delete,
    Copy,
    Move,
    Pane(usize),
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

struct App {
    hwnd: HWND,
    edit: HWND,
    tabs: Vec<Tab>,
    active_tab: usize,
    view: ViewMode,
    preview: bool,
    collapsed: HashSet<DateGroup>,
    engine: Option<ExplorerStorage>,
    sizes_cached: bool,
    status: String,
    client: RECT,
    edit_rect: RECT,
    buttons: Vec<Button>,
    tab_hits: Vec<Button>,
    hits: Vec<Hit>,
    fonts: Fonts,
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

/// Pane rectangles for the current dual/single and preview state. Pure so the
/// layout can be tested without a window.
fn pane_rects(client: RECT, dual: bool, preview: bool) -> [RECT; 2] {
    let preview_w = if preview { PREVIEW_W } else { 0 };
    let area = RECT::new(
        0,
        TAB_H + BAR_H,
        client.w(),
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

fn list_entries(engine: &Option<ExplorerStorage>, path: &Path) -> (Vec<Entry>, Option<String>) {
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
        let allocated = engine
            .as_ref()
            .and_then(|e| e.folder_size(&p, Metric::Physical));
        entries.push(Entry {
            name: item.file_name().to_string_lossy().into_owned(),
            path: p,
            is_dir,
            size: md.len(),
            allocated,
            modified_local: modified,
            group,
        });
    }
    let rank = |g: DateGroup| DateGroup::ALL.iter().position(|&x| x == g).unwrap_or(99);
    entries.sort_by(|a, b| {
        rank(a.group)
            .cmp(&rank(b.group))
            .then_with(|| b.is_dir.cmp(&a.is_dir))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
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

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

impl App {
    fn new(hwnd: HWND, edit: HWND, start: PathBuf) -> App {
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
            tabs: Vec::new(),
            active_tab: 0,
            view: ViewMode::Details,
            preview: true,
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
            buttons: Vec::new(),
            tab_hits: Vec::new(),
            hits: Vec::new(),
            fonts: make_fonts(),
        };
        let right = start
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| start.clone());
        app.tabs.push(Tab {
            panes: [Pane::new(start), Pane::new(right)],
            active: 0,
            dual: true,
        });
        for p in 0..2 {
            app.load_pane(0, p);
        }
        app.sync_address();
        app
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
        let path = self.tabs[tab].panes[pane].path.clone();
        let (entries, error) = list_entries(&self.engine, &path);
        let groups = group_entries(&entries);
        let p = &mut self.tabs[tab].panes[pane];
        p.entries = entries;
        p.groups = groups;
        p.selected = if p.entries.is_empty() { None } else { Some(0) };
        p.scroll = 0;
        if let Some(e) = error {
            self.status = e;
        }
    }

    fn reload_all(&mut self) {
        for tab in 0..self.tabs.len() {
            for pane in 0..2 {
                self.load_pane(tab, pane);
            }
        }
    }

    fn navigate(&mut self, tab: usize, pane: usize, path: PathBuf) {
        if !path.is_dir() {
            self.status = format!("Not a folder: {}", path.display());
            return;
        }
        let p = &mut self.tabs[tab].panes[pane];
        if p.path == path {
            return;
        }
        p.history.truncate(p.hist_pos + 1);
        p.history.push(path.clone());
        p.hist_pos = p.history.len() - 1;
        p.path = path;
        self.load_pane(tab, pane);
        if tab == self.active_tab && pane == self.tab().active {
            self.sync_address();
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

    fn confirm(&self, text: &str) -> bool {
        let m = wide(text);
        let c = wide("Explorer");
        (unsafe { MessageBoxW(self.hwnd, m.as_ptr(), c.as_ptr(), MB_YESNO | MB_ICONWARNING) })
            == IDYES
    }
    fn shell_op(&self, func: u32, from: &Path, to: Option<&Path>, flags: u16) -> i32 {
        let mut from_w: Vec<u16> = from.as_os_str().encode_wide().collect();
        from_w.push(0);
        from_w.push(0);
        let to_w: Option<Vec<u16>> = to.map(|p| {
            let mut v: Vec<u16> = p.as_os_str().encode_wide().collect();
            v.push(0);
            v.push(0);
            v
        });
        let op = ShFileOpStructW {
            hwnd: self.hwnd,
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
        unsafe { SHFileOperationW(&op) }
    }

    fn delete_selected(&mut self) {
        let Some(e) = self.selected_entry() else {
            return;
        };
        if !self.confirm(&format!("Send '{}' to the Recycle Bin?", e.name)) {
            return;
        }
        let code = self.shell_op(
            FO_DELETE,
            &e.path,
            None,
            FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI,
        );
        self.status = if code == 0 {
            format!("Recycled {}", e.name)
        } else {
            format!("Delete failed (code {code})")
        };
        self.reload_all();
    }

    fn transfer(&mut self, copy: bool) {
        let Some(e) = self.selected_entry() else {
            return;
        };
        let dest = self.other_pane_path();
        let verb = if copy { "Copy" } else { "Move" };
        if !self.confirm(&format!("{verb} '{}' to '{}'?", e.name, dest.display())) {
            return;
        }
        let code = self.shell_op(
            if copy { FO_COPY } else { FO_MOVE },
            &e.path,
            Some(&dest),
            FOF_NOCONFIRMATION | FOF_NOERRORUI,
        );
        self.status = if code == 0 {
            format!("{verb}ed {} to {}", e.name, dest.display())
        } else {
            format!("{verb} failed (code {code})")
        };
        self.reload_all();
    }

    fn selected_entry(&self) -> Option<Entry> {
        let p = self.active_pane();
        p.selected.and_then(|i| p.entries.get(i)).cloned()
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
                let active = {
                    let t = self.tab_mut();
                    t.active = 1 - t.active;
                    t.active
                };
                let _ = active;
                self.sync_address();
            }
            VK_BACK => self.go_up(),
            VK_F3 => self.preview = !self.preview,
            VK_F4 => {
                self.view = if self.view == ViewMode::Details {
                    ViewMode::Treemap
                } else {
                    ViewMode::Details
                }
            }
            VK_F5 => self.transfer(true),
            VK_F6 => self.transfer(false),
            VK_F7 => self.new_folder(),
            VK_DELETE => self.delete_selected(),
            VK_UP | VK_DOWN => {
                let delta = if vk == VK_UP { -1 } else { 1 };
                let p = self.active_pane_mut();
                if !p.entries.is_empty() {
                    let cur = p.selected.unwrap_or(0) as i32;
                    let next = (cur + delta).clamp(0, p.entries.len() as i32 - 1) as usize;
                    p.selected = Some(next);
                }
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
        let right_start =
            w - 8 - (44 + 4 + 74 + 4 + 58 + 4 + 64 + 4 + 54 + 4 + 48 + 4 + 56 + 4 + 56);
        let edit_w = (right_start - edit_x - 46).max(120);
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
            if self.view == ViewMode::Details {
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
        push_right(Action::NewFolder, "New", 54, &mut buttons);
        push_right(Action::Delete, "Delete", 48, &mut buttons);
        push_right(Action::Copy, "Copy", 56, &mut buttons);
        push_right(Action::Move, "Move", 56, &mut buttons);
        self.buttons = buttons;
        self.edit_rect = RECT::new(edit_x, TAB_H + 9, edit_w, 22);
        unsafe {
            MoveWindow(
                self.edit,
                self.edit_rect.left,
                self.edit_rect.top,
                self.edit_rect.w(),
                self.edit_rect.h(),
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
            let mut g = Gdi::new(mem);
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
                action: b.action,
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
                action: b.action,
            });
        }
        if self.edit == 0 {
            // Headless render: stand in for the child EDIT control.
            g.fill(self.edit_rect, WHITE);
            g.frame(self.edit_rect, mix(INK, PAPER, 0.5));
            let path = short_path(&self.active_pane().path);
            g.text(self.edit_rect.inset(4), &path, fonts.small, INK, text_fmt());
        }
        // panes
        let dual = self.tab().dual;
        let count = if dual { 2 } else { 1 };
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
            if self.view == ViewMode::Details {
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
        g.text(
            header.inset(6),
            &short_path(&pane.path),
            self.fonts.body,
            INK,
            text_fmt(),
        );
        hits.push(Hit {
            rect: header,
            action: Action::Pane(pane_idx),
        });
        let content = RECT::new(rect.left + 1, rect.top + 25, rect.w() - 2, rect.h() - 26);
        match self.view {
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
        g.text(
            RECT::new(cols.left + 6, cols.top, cols.w() / 2, cols.h()),
            "Name",
            self.fonts.small,
            MUTED,
            text_fmt(),
        );
        g.text(
            RECT::new(cols.left + cols.w() / 2, cols.top, 120, cols.h()),
            "Size",
            self.fonts.small,
            MUTED,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        g.text(
            RECT::new(cols.right - 170, cols.top, 160, cols.h()),
            "Modified",
            self.fonts.small,
            MUTED,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        let list = RECT::new(rect.left, cols.bottom, rect.w(), rect.bottom - cols.bottom);
        // Flat display rows: group headers plus entries.
        enum Row {
            Group(DateGroup, usize),
            Entry(usize),
        }
        let mut rows: Vec<Row> = Vec::new();
        for (group, start, len) in &pane.groups {
            rows.push(Row::Group(*group, *len));
            if !self.collapsed.contains(group) {
                for i in *start..*start + *len {
                    rows.push(Row::Entry(i));
                }
            }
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
                    if pane.selected == Some(*i) {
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
                    g.text(
                        RECT::new(r.left + 6, r.top, r.w() * 55 / 100, r.h()),
                        &name,
                        self.fonts.body,
                        if e.is_dir { COBALT } else { INK },
                        text_fmt(),
                    );
                    g.text(
                        RECT::new(r.left + r.w() * 55 / 100, r.top, 120, r.h()),
                        &size,
                        self.fonts.small,
                        MUTED,
                        DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                    g.text(
                        RECT::new(r.right - 170, r.top, 160, r.h()),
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
            if pane.selected == Some(i) {
                g.frame(r, COBALT);
                g.frame(r.inset(1), COBALT);
            }
            hits.push(Hit {
                rect: r,
                action: Action::TreeCell(pane_idx, i),
            });
        }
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
        let Some(e) = self.selected_entry() else {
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
        if e.is_dir {
            let size = e.allocated.map(fmt_size).unwrap_or_else(|| "-".to_string());
            g.text(
                body,
                &format!("Folder\n\n{}\n\nSize on disk: {size}", short_path(&e.path)),
                self.fonts.body,
                INK,
                DT_LEFT | DT_TOP | DT_WORDBREAK | DT_NOPREFIX,
            );
            return;
        }
        use std::io::Read;
        let mut buf = vec![0u8; 32 * 1024];
        let n = std::fs::File::open(&e.path)
            .and_then(|mut f| f.read(&mut buf))
            .unwrap_or(0);
        buf.truncate(n);
        if buf.contains(&0) {
            g.text(
                body,
                &format!("Binary file\n\n{}\n\n{} bytes", e.name, e.size),
                self.fonts.body,
                INK,
                DT_LEFT | DT_TOP | DT_WORDBREAK | DT_NOPREFIX,
            );
            return;
        }
        let text = String::from_utf8_lossy(&buf);
        let mut lines = String::new();
        for line in text.lines().take(60) {
            lines.push_str(line);
            lines.push('\n');
        }
        g.text(
            body,
            &lines,
            self.fonts.mono,
            INK,
            DT_LEFT | DT_TOP | DT_NOPREFIX,
        );
    }

    fn click(&mut self, x: i32, y: i32, double: bool) {
        let action = self
            .buttons
            .iter()
            .chain(self.tab_hits.iter())
            .find(|b| b.rect.contains(x, y))
            .map(|b| b.action)
            .or_else(|| {
                self.hits
                    .iter()
                    .find(|h| h.rect.contains(x, y))
                    .map(|h| h.action)
            });
        let Some(action) = action else { return };
        match action {
            Action::Tab(i) => {
                self.active_tab = i;
                self.sync_address();
                self.relayout(self.client.w(), self.client.h());
            }
            Action::NewTab => self.new_tab(),
            Action::Back => self.go_history(true),
            Action::Forward => self.go_history(false),
            Action::Up => self.go_up(),
            Action::Go => self.address_go(),
            Action::ToggleView => {
                self.view = if self.view == ViewMode::Details {
                    ViewMode::Treemap
                } else {
                    ViewMode::Details
                };
                self.relayout(self.client.w(), self.client.h());
            }
            Action::ToggleDual => {
                let t = self.tab_mut();
                t.dual = !t.dual;
                t.active = t.active.min(if t.dual { 1 } else { 0 });
                self.relayout(self.client.w(), self.client.h());
            }
            Action::TogglePreview => {
                self.preview = !self.preview;
                self.relayout(self.client.w(), self.client.h());
            }
            Action::NewFolder => self.new_folder(),
            Action::Delete => self.delete_selected(),
            Action::Copy => self.transfer(true),
            Action::Move => self.transfer(false),
            Action::Pane(p) => {
                self.tab_mut().active = p;
                self.sync_address();
                unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
            }
            Action::Row(p, i) => {
                self.tab_mut().active = p;
                self.tabs[self.active_tab].panes[p].selected = Some(i);
                let target = self.tabs[self.active_tab].panes[p].entries.get(i).cloned();
                if double {
                    if let Some(e) = target {
                        if e.is_dir {
                            self.navigate(self.active_tab, p, e.path);
                        }
                    }
                }
                self.sync_address();
                unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
            }
            Action::Group(p, group) => {
                self.tab_mut().active = p;
                if !self.collapsed.remove(&group) {
                    self.collapsed.insert(group);
                }
                unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
            }
            Action::TreeCell(p, i) => {
                self.tab_mut().active = p;
                self.tabs[self.active_tab].panes[p].selected = Some(i);
                let target = self.tabs[self.active_tab].panes[p].entries.get(i).cloned();
                if double {
                    if let Some(e) = target {
                        if e.is_dir {
                            self.navigate(self.active_tab, p, e.path);
                        }
                    }
                }
                self.sync_address();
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
            let mut g = Gdi::new(mem);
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
                let mut a = app.lock().unwrap();
                a.click(x, y, msg == WM_LBUTTONDBLCLK);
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
        let mut app = App::new(0, 0, start);
        if treemap {
            app.view = ViewMode::Treemap;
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
        let mut app = App::new(hwnd, edit, start);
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
        assert_eq!(dual[0].w(), (1440 - 300) / 2);
        assert_eq!(dual[0].right, dual[1].left);
        assert_eq!(dual[1].w(), (1440 - 300) / 2);
        let single = pane_rects(client, false, false);
        assert_eq!(single[0].w(), 1440);
        assert_eq!(single[1].w(), 0);
        let no_preview = pane_rects(client, true, false);
        assert_eq!(no_preview[0].w(), 720);
    }

    #[test]
    fn sizes_are_human_readable() {
        assert_eq!(fmt_size(0), "0 B");
        assert_eq!(fmt_size(1023), "1023 B");
        assert_eq!(fmt_size(1024), "1.0 KB");
        assert_eq!(fmt_size(5 * 1024 * 1024 * 1024), "5.0 GB");
    }
}
