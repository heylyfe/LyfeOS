//! The launcher window: state, keyboard model, hotkey, tray and search
//! orchestration. Painting lives in `paint.rs`, the scripted GUI driver in
//! `testscript.rs`.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use search_core::engine::{FileSearcher, FileSourceKind, FileUpdate, SearchConfig, SearchService};
use search_core::model::{Action, ProviderStatus, SearchHit, SearchRequest, Source, SourceMask};
use search_core::providers::everything::EverythingClient;
use search_core::query::Query;

use super::config::{Config, ThemePref};
use super::glyph;
use super::icon_cache::{self, IconReady};
use super::log::Log;
use super::render::{Fonts, Palette, Theme};
use super::sections::{self, GroupedResults, Row};
use super::testscript::{self, ScriptTarget, StateDump};
use super::win32::*;
use hotkeys::Shortcut;

pub const EDIT_ID: i32 = 100;
pub const LIST_ID: i32 = 101;
const HOTKEY_ID: i32 = 1;
const TRAY_ID: u32 = 1;

const WINDOW_W: i32 = 760;
const WINDOW_H: i32 = 580;
const PAD: i32 = 14;
const FIELD_H: i32 = 52;
const EDIT_H: i32 = 32;
const TABS_H: i32 = 28;
const FOOTER_H: i32 = 40;
const ACTION_H: i32 = 36;
const ROW_H: i32 = 52;
const HEADER_H: i32 = 30;
const ICON: i32 = 32;

const GWLP_USERDATA: i32 = -21;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Edit,
    List,
}

#[derive(Clone, Debug)]
pub enum Choice {
    Launch(Action),
    Reveal(PathBuf),
    CopyPath(String),
    CopyName(String),
}

impl Choice {
    pub fn label(&self) -> &'static str {
        match self {
            Choice::Launch(_) => "Open",
            Choice::Reveal(_) => "Open location",
            Choice::CopyPath(_) => "Copy path",
            Choice::CopyName(_) => "Copy name",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ActionsState {
    pub choices: Vec<Choice>,
    pub index: usize,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Layout {
    pub client: RECT,
    /// The rounded query box, with the magnifier and the edit control.
    pub field: RECT,
    pub seal: RECT,
    pub edit: RECT,
    pub tabs: RECT,
    pub header_rule_y: i32,
    pub actions: RECT,
    pub list: RECT,
    pub scroll: RECT,
    pub footer: RECT,
}

impl Layout {
    pub fn compute(width: i32, height: i32, dpi: i32, actions_open: bool) -> Self {
        let s = |v: i32| (v * dpi + 48) / 96;
        let pad = s(PAD);
        let footer_h = s(FOOTER_H);
        let field = RECT::new(pad, pad, width - pad * 2, s(FIELD_H));
        let tabs = RECT::new(pad, field.bottom + s(8), width - pad * 2, s(TABS_H));
        let action_h = if actions_open { s(ACTION_H) } else { 0 };
        let actions = RECT::new(pad, tabs.bottom + s(4), width - pad * 2, action_h);
        let header_rule_y = actions.bottom + s(4);
        let list_top = header_rule_y + s(2);
        let list_bottom = (height - footer_h - s(2)).max(list_top + s(40));
        let edit_left = field.left + s(48);
        Self {
            client: RECT::new(0, 0, width, height),
            field,
            seal: RECT::new(field.left + s(16), field.top + s(15), s(22), s(22)),
            edit: RECT::new(
                edit_left,
                field.top + (field.h() - s(EDIT_H)) / 2,
                (field.right - s(14) - edit_left).max(s(80)),
                s(EDIT_H),
            ),
            tabs,
            header_rule_y,
            actions,
            list: RECT::new(s(8), list_top, width - s(20), list_bottom - list_top),
            scroll: RECT::new(width - s(8), list_top, s(3), list_bottom - list_top),
            footer: RECT::new(0, height - footer_h, width, footer_h),
        }
    }
}

pub(crate) struct BackBuffer {
    pub(crate) hdc: HDC,
    pub(crate) bitmap: HBITMAP,
    pub(crate) old: isize,
    pub(crate) width: i32,
    pub(crate) height: i32,
}

impl BackBuffer {
    pub(crate) fn ensure(&mut self, reference: HDC, width: i32, height: i32) {
        if self.hdc != 0 && self.width == width && self.height == height {
            return;
        }
        self.destroy();
        if width <= 0 || height <= 0 {
            return;
        }
        unsafe {
            let hdc = CreateCompatibleDC(reference);
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(reference, &bmi, 0, &mut bits, 0, 0);
            if hdc == 0 || bitmap == 0 {
                if hdc != 0 {
                    DeleteDC(hdc);
                }
                if bitmap != 0 {
                    DeleteObject(bitmap);
                }
                return;
            }
            let old = SelectObject(hdc, bitmap);
            self.hdc = hdc;
            self.bitmap = bitmap;
            self.old = old;
            self.width = width;
            self.height = height;
        }
    }

    fn destroy(&mut self) {
        unsafe {
            if self.hdc != 0 {
                SelectObject(self.hdc, self.old);
                DeleteDC(self.hdc);
                self.hdc = 0;
            }
            if self.bitmap != 0 {
                DeleteObject(self.bitmap);
                self.bitmap = 0;
            }
        }
        self.width = 0;
        self.height = 0;
    }
}

impl Drop for BackBuffer {
    fn drop(&mut self) {
        self.destroy();
    }
}

struct SearchPayload {
    generation: u64,
    update: FileUpdate,
}

pub struct AppOptions {
    pub config: Config,
    pub dry_run: bool,
    pub debug: bool,
    pub log: Log,
    pub config_path: Option<PathBuf>,
    pub started: Instant,
    pub everything_hwnd: Option<isize>,
    /// Diagnostics/tests: pretend the window is at this DPI (font and layout
    /// scaling without changing the real monitor DPI).
    pub force_dpi: Option<i32>,
    /// Scripted headless run: enables offscreen latency sampling.
    pub test_mode: bool,
    pub offscreen: bool,
}

/// A cached antialiased glyph raster plus the colors it was generated for.
pub(crate) struct GlyphEntry {
    pub fg: u32,
    pub bg: u32,
    pub raster: glyph::Raster,
}

pub struct App {
    pub(crate) hwnd: HWND,
    pub(crate) edit: HWND,
    pub(crate) list: HWND,
    placeholder: HWND,
    pub(crate) instance: HINSTANCE,
    pub(crate) dpi: i32,
    pub(crate) theme: Theme,
    pub(crate) palette: Palette,
    pub(crate) fonts: Fonts,
    pub(crate) high_contrast: bool,
    pub(crate) config: Config,
    pub(crate) service: SearchService,
    everything: Option<Arc<EverythingClient>>,
    cancel: search_core::cancel::CancelSource,
    generation: u64,
    pub(crate) query: String,
    focus_state: Focus,
    local_hits: Vec<SearchHit>,
    file_hits: Vec<SearchHit>,
    pub(crate) grouped: sections::GroupedResults,
    pub(crate) selected_hit: usize,
    wheel_remainder: i32,
    pub(crate) hover_row: Option<usize>,
    pub(crate) hover_chip: Option<usize>,
    /// The profile folder, stripped from painted paths.
    pub(crate) home: Option<String>,
    pub(crate) icons: icon_cache::IconCache,
    pub(crate) seal_glyph: Option<GlyphEntry>,
    pub(crate) spark_glyph: Option<GlyphEntry>,
    pub(crate) filter: SourceMask,
    pub(crate) file_status: ProviderStatus,
    pub(crate) file_source: FileSourceKind,
    pub(crate) file_scanned: usize,
    pub(crate) file_elapsed_ms: u64,
    pub(crate) actions: Option<ActionsState>,
    pub(crate) visible: bool,
    last_foreground: HWND,
    tray: bool,
    tray_icon: HICON,
    taskbar_created: u32,
    pub(crate) hotkey_label: String,
    pub(crate) hotkey_ok: bool,
    pub(crate) dry_run: bool,
    pub(crate) debug: bool,
    pub(crate) latencies: Vec<u64>,
    pub(crate) query_started: Option<Instant>,
    pub(crate) log: Log,
    config_path: Option<PathBuf>,
    pub(crate) test_mode: bool,
    offscreen: bool,
    initializing: bool,
    dismissed: bool,
    pub(crate) back: BackBuffer,
    pub(crate) layout: Layout,
    pub(crate) notice: Option<String>,
    started: Instant,
    edit_brush: HBRUSH,
    list_brush: HBRUSH,
    suppress_blur: bool,
    tray_menu_open: bool,
    quitting: bool,
}

impl App {
    pub fn new(hwnd: HWND, instance: HINSTANCE, options: AppOptions) -> Self {
        let dpi = options
            .force_dpi
            .unwrap_or_else(|| unsafe { GetDpiForWindow(hwnd) } as i32);
        let dpi = if dpi <= 0 { 96 } else { dpi };
        let mut search_config = SearchConfig::default();
        if !options.config.file_roots.is_empty() {
            search_config.files.roots = options.config.file_roots.clone();
        }
        search_config.files.budget =
            std::time::Duration::from_millis(options.config.scan_budget_ms);
        search_config.files.max_results = options.config.scan_max_results;
        search_config.file_result_limit = options.config.result_limit;
        search_config.enable_everything = options.config.enable_everything;
        search_config.enable_file_scan = options.config.enable_file_scan;
        search_config.catalog.include_recent = options.config.include_recent;
        search_config.catalog.include_history = options.config.include_history;
        if !options.config.include_history { search_config.catalog.history_path = None; }
        search_config.storage_feed = options.config.storage_feed.clone();
        search_config.storage_max_age = if options.config.storage_max_age_hours == 0 {
            None
        } else {
            Some(std::time::Duration::from_secs(
                options.config.storage_max_age_hours.saturating_mul(3600),
            ))
        };
        let everything = if options.config.enable_everything {
            match options.everything_hwnd {
                Some(hwnd) => EverythingClient::with_ipc_window(hwnd).ok().map(Arc::new),
                None => EverythingClient::connect().map(Arc::new),
            }
        } else {
            None
        };
        let service = SearchService::deferred(search_config).with_everything(everything.clone());
        let high_contrast = detect_high_contrast();
        let theme = detect_theme(options.config.theme, high_contrast);
        let mut app = Self {
            hwnd,
            edit: 0,
            list: 0,
            placeholder: 0,
            instance,
            dpi,
            theme,
            palette: Palette::for_theme(theme),
            fonts: Fonts::create(dpi),
            high_contrast,
            config: options.config,
            service,
            everything,
            cancel: search_core::cancel::CancelSource::new(),
            generation: 0,
            query: String::new(),
            focus_state: Focus::Edit,
            local_hits: Vec::new(),
            file_hits: Vec::new(),
            grouped: sections::GroupedResults::default(),
            selected_hit: 0,
            wheel_remainder: 0,
            hover_row: None,
            hover_chip: None,
            home: std::env::var("USERPROFILE").ok(),
            icons: icon_cache::IconCache::new(hwnd),
            seal_glyph: None,
            spark_glyph: None,
            filter: SourceMask::ALL,
            file_status: ProviderStatus::Disabled,
            file_source: FileSourceKind::Disabled,
            file_scanned: 0,
            file_elapsed_ms: 0,
            actions: None,
            visible: false,
            last_foreground: 0,
            tray: false,
            tray_icon: 0,
            taskbar_created: 0,
            hotkey_label: String::new(),
            hotkey_ok: false,
            dry_run: options.dry_run,
            debug: options.debug,
            latencies: Vec::new(),
            query_started: None,
            log: options.log,
            config_path: options.config_path,
            test_mode: options.test_mode,
            offscreen: options.offscreen,
            initializing: false,
            dismissed: false,
            started: options.started,
            back: BackBuffer {
                hdc: 0,
                bitmap: 0,
                old: 0,
                width: 0,
                height: 0,
            },
            layout: Layout::default(),
            notice: None,
            edit_brush: 0,
            list_brush: 0,
            suppress_blur: false,
            tray_menu_open: false,
            quitting: false,
        };
        app.hotkey_label = app.config.hotkey.label();
        app.icons.set_size(app.s(ICON));
        // A hidden test window is never positioned, so size it here to match
        // what `show` would give at this scaling.
        if app.offscreen {
            unsafe { MoveWindow(hwnd, 0, 0, app.s(WINDOW_W), app.s(WINDOW_H), 0) };
        }
        app
    }

    pub fn start(&mut self) {
        unsafe {
            self.taskbar_created = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        }
        self.register_hotkey();
        if self.config.tray && !self.test_mode {
            self.add_tray();
        }
    }

    // Hidden startup only needs the message window, hotkey and optional tray.
    // Delay native controls, initial results and painting until first use.
    fn ensure_controls(&mut self) {
        if self.edit != 0 || self.initializing {
            return;
        }
        self.initializing = true;
        unsafe {
            let edit_class = wide("EDIT");
            self.edit = CreateWindowExW(
                0,
                edit_class.as_ptr(),
                std::ptr::null(),
                WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL | ES_NOHIDESEL,
                0,
                0,
                10,
                10,
                self.hwnd,
                EDIT_ID as HMENU,
                self.instance,
                std::ptr::null_mut(),
            );
            let list_class = wide("LISTBOX");
            self.list = CreateWindowExW(
                0,
                list_class.as_ptr(),
                wide("Search results").as_ptr(),
                WS_CHILD
                    | WS_VISIBLE
                    | LBS_NOTIFY
                    | LBS_OWNERDRAWVARIABLE
                    | LBS_HASSTRINGS
                    | LBS_NOINTEGRALHEIGHT,
                0,
                0,
                10,
                10,
                self.hwnd,
                LIST_ID as HMENU,
                self.instance,
                std::ptr::null_mut(),
            );
            SendMessageW(self.edit, WM_SETFONT, self.fonts.input as usize, 1);
            // No inner margin: the field's padding comes from the layout.
            SendMessageW(self.edit, EM_SETMARGINS, 3, 0);
            let static_class = wide("STATIC");
            let placeholder = wide("Search apps, files and settings…");
            self.placeholder = CreateWindowExW(
                0,
                static_class.as_ptr(),
                placeholder.as_ptr(),
                WS_CHILD | WS_VISIBLE | SS_LEFT | SS_NOPREFIX | SS_CENTERIMAGE,
                0,
                0,
                10,
                10,
                self.hwnd,
                0,
                self.instance,
                std::ptr::null_mut(),
            );
            SendMessageW(self.placeholder, WM_SETFONT, self.fonts.input as usize, 1);
            EnableWindow(self.placeholder, 0);
        }
        self.log.write(format!(
            "HISTORY path={:?} items={} queries={}",
            self.service.catalog().history.path(),
            self.service.catalog().history.len(),
            self.service.catalog().history.query_len()
        ));
        self.apply_theme();
        self.relayout();
        self.restart();
        self.initializing = false;
        self.log.write(format!("CONTROLS ready edit={} list={}", self.edit, self.list));
    }

    pub fn row_h(&self) -> i32 {
        self.s(ROW_H)
    }

    pub(crate) fn header_h(&self) -> i32 {
        self.s(HEADER_H)
    }

    /// Regenerate the cached antialiased glyph rasters for the current DPI and
    /// palette. Cheap no-op when nothing changed.
    pub(crate) fn refresh_glyphs(&mut self) {
        let size = self.s(22).max(8);
        let fg = self.palette.accent;
        let bg = self.palette.input_bg;
        let stale = self
            .seal_glyph
            .as_ref()
            .map(|entry| entry.fg != fg || entry.bg != bg || entry.raster.width != size)
            .unwrap_or(true);
        if stale {
            self.seal_glyph = Some(GlyphEntry {
                fg,
                bg,
                raster: glyph::magnifier(size, fg, bg),
            });
        }

        let spark_size = self.s(12).max(8);
        let spark_fg = self.palette.accent;
        let spark_bg = self.palette.bg;
        let spark_stale = self
            .spark_glyph
            .as_ref()
            .map(|entry| {
                entry.fg != spark_fg
                    || entry.bg != spark_bg
                    || entry.raster.width != spark_size
            })
            .unwrap_or(true);
        if spark_stale {
            self.spark_glyph = Some(GlyphEntry {
                fg: spark_fg,
                bg: spark_bg,
                raster: glyph::spark(spark_size, spark_fg, spark_bg),
            });
        }
    }

    /// Fill the search box as if the user had typed (used by `--query` and
    /// screenshots). EN_CHANGE drives the normal search path.
    pub fn prime_query(&mut self, text: &str) {
        self.ensure_controls();
        let text = wide(text);
        unsafe { SetWindowTextW(self.edit, text.as_ptr()) };
    }

    pub fn s(&self, value: i32) -> i32 {
        (value * self.dpi + 48) / 96
    }

    pub fn focus(&self) -> Focus {
        // A hidden window (headless tests) has no real keyboard focus, so fall
        // back to the logical focus the app last set.
        let actual = unsafe { GetFocus() };
        if actual == self.list {
            Focus::List
        } else if actual == self.edit {
            Focus::Edit
        } else {
            self.focus_state
        }
    }

    fn set_focus(&mut self, focus: Focus) {
        self.focus_state = focus;
        // The query box underline and the selection's focus mark follow it.
        unsafe {
            InvalidateRect(self.hwnd, &self.layout.field, 0);
            InvalidateRect(self.list, std::ptr::null(), 0);
        }
        let target = match focus {
            Focus::Edit => self.edit,
            Focus::List => self.list,
        };
        if !self.offscreen { unsafe { SetFocus(target) }; }
    }

    pub fn register_hotkey(&mut self) {
        // Headless/scripted runs must never claim a global hotkey or touch the
        // owner's input: the policy is no desktop interference during tests.
        if self.test_mode {
            self.hotkey_ok = true;
            self.hotkey_label = self.config.hotkey.label();
            return;
        }
        let taken = hotkeys::windows::take(self.hwnd as _, HOTKEY_ID, Shortcut::Search);
        self.hotkey_ok = taken.is_ok();
        let (Ok(keys) | Err(keys)) = taken;
        self.hotkey_label = keys.to_string();
        if self.hotkey_ok {
            self.log.write(format!("HOTKEY registered {keys}"));
        } else if unsafe { FindWindowW(wide("LyfeOS.Helper.Window").as_ptr(), std::ptr::null()) }
            != 0
        {
            // Helper has the keys, and opens this window with `--toggle`.
            self.hotkey_ok = true;
            self.log.write(format!("HOTKEY left to Helper {keys}"));
        } else {
            self.notice = Some(format!("{keys} is used by another app"));
            self.log.write(format!("HOTKEY failed {keys}"));
        }
    }

    pub(crate) fn relayout(&mut self) {
        let mut client = RECT::default();
        unsafe { GetClientRect(self.hwnd, &mut client) };
        self.layout = Layout::compute(client.w(), client.h(), self.dpi, self.actions.is_some());
        unsafe {
            MoveWindow(
                self.edit,
                self.layout.edit.left,
                self.layout.edit.top,
                self.layout.edit.w(),
                self.layout.edit.h(),
                1,
            );
            MoveWindow(
                self.placeholder,
                self.layout.edit.left,
                self.layout.edit.top,
                self.layout.edit.w(),
                self.layout.edit.h(),
                1,
            );
            MoveWindow(
                self.list,
                self.layout.list.left,
                self.layout.list.top,
                self.layout.list.w(),
                self.layout.list.h(),
                1,
            );
        }
        self.refresh_glyphs();
        self.apply_region();
    }

    pub(crate) fn apply_region(&mut self) {
        if self.high_contrast {
            unsafe { SetWindowRgn(self.hwnd, 0, 1) };
            return;
        }
        // Windows 11 rounds the corners itself, smoothly and with a shadow;
        // the region is only for systems that refuse.
        let round = DWMWCP_ROUND;
        let rounded = unsafe {
            DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &round as *const u32 as *const _,
                4,
            )
        } == 0;
        if rounded {
            unsafe { SetWindowRgn(self.hwnd, 0, 1) };
            return;
        }
        let client = self.layout.client;
        let radius = self.s(16);
        unsafe {
            let region = CreateRoundRectRgn(0, 0, client.w() + 1, client.h() + 1, radius, radius);
            if region != 0 {
                SetWindowRgn(self.hwnd, region, 1);
            }
        }
    }

    pub(crate) fn apply_theme(&mut self) {
        self.high_contrast = detect_high_contrast();
        self.theme = detect_theme(self.config.theme, self.high_contrast);
        self.palette = Palette::for_theme(self.theme);
        self.refresh_glyphs();
        unsafe {
            if self.edit_brush != 0 {
                DeleteObject(self.edit_brush);
            }
            if self.list_brush != 0 {
                DeleteObject(self.list_brush);
            }
            self.edit_brush = CreateSolidBrush(self.palette.input_bg);
            self.list_brush = CreateSolidBrush(self.palette.bg);
            InvalidateRect(self.hwnd, std::ptr::null(), 1);
            if self.list != 0 {
                InvalidateRect(self.list, std::ptr::null(), 1);
            }
        }
    }

    pub(crate) fn position_window(&mut self) {
        unsafe {
            let mut point = POINT::default();
            GetCursorPos(&mut point);
            let anchor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(anchor, &mut info) != 0 {
                let work = info.rcWork;
                let width = self.s(WINDOW_W).min(work.w() - self.s(24)).max(self.s(360));
                let height = self.s(WINDOW_H).min(work.h() - self.s(48)).max(self.s(240));
                let x = work.left + (work.w() - width) / 2;
                let y = work.top + (work.h() - height) / 3;
                MoveWindow(self.hwnd, x, y, width, height, 0);
            }
        }
    }

    pub fn show(&mut self) {
        if self.initializing { return; }
        self.ensure_controls();
        if self.visible {
            return;
        }
        self.ensure_everything();
        self.service.catalog_mut().maybe_refresh();
        if self.dismissed {
            self.dismissed = false;
            self.restart();
        }
        if self.offscreen {
            self.visible = true;
            self.focus_state = Focus::Edit;
            return;
        }
        self.suppress_blur = true;
        self.last_foreground = unsafe { GetForegroundWindow() };
        self.visible = true;
        self.position_window();
        unsafe {
            ShowWindow(self.hwnd, SW_SHOW);
            SetForegroundWindow(self.hwnd);
            self.set_focus(Focus::Edit);
            SendMessageW(self.edit, EM_SETSEL, 0, -1);
            InvalidateRect(self.hwnd, std::ptr::null(), 1);
        }
        self.suppress_blur = false;
        self.log.write(format!(
            "SHOW {} ms",
            self.started.elapsed().as_millis()
        ));
    }

    pub fn hide(&mut self, restore_focus: bool) {
        if !self.visible {
            return;
        }
        self.visible = false;
        self.dismissed = true;
        self.cancel.cancel();
        self.generation += 1;
        self.actions = None;
        // EN_CHANGE fires synchronously. Clear the model first so it cannot
        // start an empty search and recreate the buffer during dismissal.
        self.query.clear();
        self.query_started = None;
        unsafe {
            ShowWindow(self.hwnd, SW_HIDE);
            let empty = wide("");
            SetWindowTextW(self.edit, empty.as_ptr());
        }
        self.local_hits = Vec::new();
        self.file_hits = Vec::new();
        self.grouped = GroupedResults::default();
        self.selected_hit = 0;
        self.file_status = ProviderStatus::Disabled;
        self.file_source = FileSourceKind::Disabled;
        self.file_scanned = 0;
        self.file_elapsed_ms = 0;
        self.notice = None;
        self.sync_list();
        self.back.destroy();
        self.icons.suspend();
        self.service.release_untracked_catalog();
        if self.offscreen && self.query.is_empty() && self.grouped.hits.is_empty()
            && self.back.hdc == 0 && self.back.bitmap == 0 && self.cancel.generation() > 0
        {
            self.log.write("DISMISSED idle");
        }
        if !self.offscreen && restore_focus && self.last_foreground != 0 {
            unsafe { SetForegroundWindow(self.last_foreground) };
        }
    }

    pub fn toggle(&mut self) {
        if self.visible {
            self.hide(true);
        } else {
            self.show();
        }
    }

    fn ensure_everything(&mut self) {
        if !self.config.enable_everything || self.everything.is_some() {
            return;
        }
        if search_core::providers::everything::find_ipc_window().is_some() {
            if let Some(client) = EverythingClient::connect() {
                let client = Arc::new(client);
                self.everything = Some(Arc::clone(&client));
                self.service.set_everything(Some(client));
            }
        }
    }

    fn request(&self) -> SearchRequest {
        SearchRequest::new(self.query.clone())
            .with_limit(self.config.result_limit.max(10))
            .with_sources(self.filter)
    }

    pub(crate) fn set_query(&mut self, text: String) {
        let text: String = text.chars().take(512).collect();
        if text == self.query {
            return;
        }
        self.query = text;
        self.notice = None;
        self.actions = None;
        self.restart();
    }

    pub(crate) fn set_filter(&mut self, mask: SourceMask) {
        if self.filter == mask {
            return;
        }
        self.filter = mask;
        self.actions = None;
        self.restart();
    }

    fn restart(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.cancel.cancel();
        self.cancel = search_core::cancel::CancelSource::new();
        self.file_hits.clear();
        self.file_scanned = 0;
        self.file_elapsed_ms = 0;
        self.file_status = if self.query.is_empty() {
            ProviderStatus::Disabled
        } else {
            ProviderStatus::Scanning
        };
        self.file_source = if self.query.is_empty() {
            FileSourceKind::Disabled
        } else {
            self.service.file_source(&Query::parse(&self.query))
        };
        self.query_started = Some(Instant::now());
        self.selected_hit = 0;
        let phase = Instant::now();
        self.refresh_local();
        let local = phase.elapsed();
        let phase = Instant::now();
        self.rebuild_rows();
        self.select_first_row();
        let sections = phase.elapsed();
        let phase = Instant::now();
        self.sync_list();
        let sync = phase.elapsed();
        if self.debug {
            self.log.write(format!(
                "PHASE local={}us sections={}us sync={}us",
                local.as_micros(),
                sections.as_micros(),
                sync.as_micros()
            ));
        }
        unsafe {
            InvalidateRect(self.hwnd, std::ptr::null(), 1);
        }
        if self.offscreen || (!self.visible && self.test_mode) {
            // Headless runs get no spontaneous WM_PAINT; render offscreen so
            // latency samples and the full paint path are still exercised.
            self.measure_offscreen_latency();
        }
        if !self.query.is_empty() {
            self.start_file_search();
        }
    }

    fn refresh_local(&mut self) {
        self.local_hits = self.service.search_local(&self.request());
        if self.debug {
            self.log.write(format!(
                "LOCAL q={:?} hits={} history_enabled={}",
                self.query,
                self.local_hits.len(),
                self.service.catalog().history_enabled()
            ));
        }
    }

    fn rebuild_rows(&mut self) {
        let mut merged: Vec<SearchHit> = self
            .local_hits
            .iter()
            .chain(self.file_hits.iter())
            .cloned()
            .collect();        // One ranked list: a strong file hit can outrank a weak app match, and
        // no source can starve the others out of the result cap.
        merged.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| source_rank(a.source()).cmp(&source_rank(b.source())))
                .then_with(|| a.item.title.cmp(&b.item.title))
                .then_with(|| a.item.id.cmp(&b.item.id))
        });
        let mut seen_ids = std::collections::HashSet::new();
        let mut seen_paths = std::collections::HashSet::new();
        let mut hits = Vec::with_capacity(merged.len().min(self.config.result_limit));
        for hit in merged {
            if !seen_ids.insert(hit.item.id.clone()) {
                continue;
            }
            if let Some(path) = &hit.item.path {
                if !seen_paths.insert(path.to_string_lossy().to_ascii_lowercase()) {
                    continue;
                }
            }
            hits.push(hit);
            if hits.len() >= self.config.result_limit {
                break;
            }
        }
        let query = Query::parse(&self.query);
        self.grouped = sections::build(&hits, &query, self.config.result_limit);
    }

    /// Put the selection on the first displayed row so keyboard order and
    /// visual order always agree (Best match/section headers first).
    fn select_first_row(&mut self) {
        if let Some(index) = self.grouped.rows.iter().find_map(|row| match row {
            Row::Hit { index, .. } => Some(*index),
            _ => None,
        }) {
            self.selected_hit = index;
        }
    }

    pub(crate) fn sync_list(&mut self) {
        self.hover_row = None;
        if self.list == 0 {
            return;
        }
        unsafe {
            if self.placeholder != 0 {
                ShowWindow(
                    self.placeholder,
                    if self.query.is_empty() { SW_SHOW } else { SW_HIDE },
                );
            }
            let top = SendMessageW(self.list, LB_GETTOPINDEX, 0, 0) as usize;
            SendMessageW(self.list, WM_SETREDRAW, 0, 0);
            SendMessageW(self.list, LB_RESETCONTENT, 0, 0);
            if self.grouped.rows.is_empty() {
                ShowWindow(self.list, SW_HIDE);
            } else {
                ShowWindow(self.list, SW_SHOW);
                // One allocation hint instead of repeated listbox growth.
                let estimate: usize = self
                    .grouped
                    .rows
                    .iter()
                    .map(|row| match row {
                        Row::Header { section, .. } => section.label().len() + 16,
                        Row::Hit { index, .. } => {
                            let hit = &self.grouped.hits[*index];
                            hit.item.title.len() + hit.item.subtitle.len() + 8
                        }
                    })
                    .sum();
                SendMessageW(
                    self.list,
                    LB_INITSTORAGE,
                    self.grouped.rows.len(),
                    estimate as isize,
                );
                for row in &self.grouped.rows {
                    let text = match row {
                        Row::Header { section, count } => {
                            format!("{} - {} results", section.label(), count)
                        }
                        Row::Hit { index, .. } => {
                            let hit = &self.grouped.hits[*index];
                            format!("{} - {}", hit.item.title, hit.item.subtitle)
                        }
                    };
                    let text = wide(&text);
                    SendMessageW(self.list, LB_ADDSTRING, 0, text.as_ptr() as isize);
                }
            }
            SendMessageW(self.list, WM_SETREDRAW, 1, 0);
            SendMessageW(self.list, LB_SETTOPINDEX, top, 0);
            if let Some(row) = self.grouped.row_of_hit(self.selected_hit) {
                SendMessageW(self.list, LB_SETCURSEL, row, 0);
            }
            InvalidateRect(self.list, std::ptr::null(), 1);
        }
        self.icons.request_hits(&self.grouped.hits);
    }

    /// Select a hit by its index in `grouped.hits` (headers are never
    /// selected) and mirror it into the listbox.
    pub(crate) fn set_selected_hit(&mut self, index: usize) {
        if self.grouped.hits.is_empty() {
            self.selected_hit = 0;
            return;
        }
        self.selected_hit = index.min(self.grouped.hits.len() - 1);
        if let Some(row) = self.grouped.row_of_hit(self.selected_hit) {
            unsafe {
                SendMessageW(self.list, LB_SETCURSEL, row, 0);
                NotifyWinEvent(
                    EVENT_OBJECT_SELECTION,
                    self.list,
                    OBJID_CLIENT,
                    (row + 1) as i32,
                );
                InvalidateRect(self.hwnd, std::ptr::null(), 0);
            }
        }
        if self.actions.is_some() {
            self.rebuild_actions();
        }
    }

    pub(crate) fn move_selection(&mut self, delta: isize) {
        if let Some(next) = self.grouped.step_hit(self.selected_hit, delta) {
            self.set_selected_hit(next);
        }
    }

    /// Scroll the list by a mouse wheel turn; the selection stays put.
    fn on_wheel(&mut self, delta: i32) {
        if self.list == 0 || self.grouped.rows.is_empty() {
            return;
        }
        let mut lines: u32 = 3;
        unsafe {
            SystemParametersInfoW(
                SPI_GETWHEELSCROLLLINES,
                0,
                &mut lines as *mut u32 as *mut _,
                0,
            );
        }
        // u32::MAX means "one screen per notch".
        let lines = lines.min(self.page_hits() as u32) as usize;
        let heights = (0..self.grouped.rows.len()).map(|row| self.row_height(row));
        let max_top = sections::max_top(heights, self.layout.list.h());
        let top = unsafe { SendMessageW(self.list, LB_GETTOPINDEX, 0, 0) } as usize;
        let next = sections::wheel_top(top, delta, lines, max_top, &mut self.wheel_remainder);
        if next != top {
            self.hover_row = None;
            unsafe {
                SendMessageW(self.list, LB_SETTOPINDEX, next, 0);
                // Repaints the scroll thumb, which the main window draws.
                InvalidateRect(self.hwnd, std::ptr::null(), 0);
            }
        }
    }

    /// Track which row or filter the pointer is over. Hover only tints; it
    /// never moves the selection.
    fn on_mouse_move(&mut self, target: HWND, lparam: isize) {
        let x = (lparam & 0xFFFF) as i16 as i32;
        let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
        let (mut row, mut chip) = (None, None);
        if target == self.list {
            let found = unsafe { SendMessageW(self.list, LB_ITEMFROMPOINT, 0, lparam) } as usize;
            // The high word is set when the point is past the last row.
            if found >> 16 == 0 {
                row = self.grouped.hit_of_row(found).map(|_| found);
            }
        } else if target == self.hwnd {
            chip = self.chip_at(x, y);
        }
        if !self.offscreen {
            let mut track = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: target,
                dwHoverTime: 0,
            };
            unsafe { TrackMouseEvent(&mut track) };
        }
        self.set_hover(row, chip);
    }

    fn set_hover(&mut self, row: Option<usize>, chip: Option<usize>) {
        if row != self.hover_row {
            self.hover_row = row;
            unsafe { InvalidateRect(self.list, std::ptr::null(), 0) };
        }
        if chip != self.hover_chip {
            self.hover_chip = chip;
            unsafe { InvalidateRect(self.hwnd, &self.layout.tabs, 0) };
        }
    }

    fn start_file_search(&mut self) {
        if self.query.is_empty() {
            return;
        }
        self.ensure_everything();
        let request = self.request();
        let searcher: FileSearcher = self.service.file_searcher();
        let token = self.cancel.token();
        let generation = self.generation;
        let hwnd = self.hwnd;
        let _ = std::thread::Builder::new()
            .name("search-files".into())
            .spawn(move || {
                let mut sink = |update: FileUpdate| post_update(hwnd, generation, update);
                searcher.search(&request, &token, &mut sink);
            });
    }

    fn apply_update(&mut self, payload: SearchPayload) {
        if payload.generation != self.generation {
            return;
        }
        let keep = self
            .grouped
            .hits
            .get(self.selected_hit)
            .map(|h| h.item.id.clone());
        match payload.update {
            FileUpdate::Hits(hits) => {
                self.file_hits = hits;
                self.rebuild_rows();
            }
            FileUpdate::Status(status) => {
                self.file_status = status;
            }
            FileUpdate::Done {
                status,
                scanned,
                elapsed_ms,
                source,
            } => {
                self.file_status = status;
                self.file_scanned = scanned;
                self.file_elapsed_ms = elapsed_ms;
                self.file_source = source;
                self.log.write(format!(
                    "FILES {} {:?} scanned={} elapsed={}ms",
                    source.label(),
                    status,
                    scanned,
                    elapsed_ms
                ));
            }
        }
        if let Some(keep) = keep {
            if let Some(index) = self.grouped.hits.iter().position(|h| h.item.id == keep) {
                self.selected_hit = index;
            }
        }
        self.selected_hit = self
            .selected_hit
            .min(self.grouped.hits.len().saturating_sub(1));
        self.sync_list();
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
    }

    fn refresh_catalog(&mut self) {
        self.ensure_controls();
        self.service.catalog_mut().refresh_apps();
        self.service.catalog_mut().refresh_recent();
        let _ = self.service.catalog_mut().history.save();
        self.notice = Some("catalog refreshed".into());
        self.restart();
    }

    fn actions_for(hit: &SearchHit) -> Vec<Choice> {
        let mut choices = vec![Choice::Launch(hit.item.action.clone())];
        if let Some(path) = &hit.item.path {
            choices.push(Choice::Reveal(path.clone()));
            choices.push(Choice::CopyPath(path.display().to_string()));
            if let Some(name) = path.file_name() {
                choices.push(Choice::CopyName(name.to_string_lossy().to_string()));
            }
        } else if let Action::OpenUri(uri) = &hit.item.action {
            choices.push(Choice::CopyPath(uri.clone()));
        }
        choices
    }

    fn open_actions(&mut self, reverse: bool) {
        let Some(hit) = self.grouped.hits.get(self.selected_hit) else {
            return;
        };
        let choices = Self::actions_for(hit);
        if choices.is_empty() {
            return;
        }
        let index = if reverse { choices.len() - 1 } else { 0 };
        self.actions = Some(ActionsState { choices, index });
        self.relayout();
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
    }

    fn rebuild_actions(&mut self) {
        let Some(hit) = self.grouped.hits.get(self.selected_hit) else {
            self.actions = None;
            return;
        };
        let choices = Self::actions_for(hit);
        let index = self
            .actions
            .as_ref()
            .map(|a| a.index.min(choices.len().saturating_sub(1)))
            .unwrap_or(0);
        self.actions = Some(ActionsState { choices, index });
    }

    fn cycle_action(&mut self, delta: isize) {
        let Some(actions) = &mut self.actions else {
            return;
        };
        if actions.choices.is_empty() {
            return;
        }
        let len = actions.choices.len() as isize;
        actions.index = ((actions.index as isize + delta).rem_euclid(len)) as usize;
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
    }

    fn execute_selected_action(&mut self) {
        let Some(actions) = self.actions.clone() else {
            return;
        };
        let Some(choice) = actions.choices.get(actions.index).cloned() else {
            return;
        };
        self.actions = None;
        self.relayout();
        if self.dry_run {
            self.log
                .write(format!("ACTION choice {} {:?}", choice.label(), choice));
            unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
            return;
        }
        match choice {
            Choice::Launch(action) => {
                self.note_query_use();
                self.launch(action);
            }
            Choice::Reveal(path) => {
                self.reveal(&path);
                unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
            }
            Choice::CopyPath(text) => {
                self.copy_text(&text);
                self.notice = Some("copied path".into());
                unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
            }
            Choice::CopyName(text) => {
                self.copy_text(&text);
                self.notice = Some("copied name".into());
                unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
            }
        }
    }

    fn activate_selected(&mut self, reveal: bool) {
        let Some(hit) = self.grouped.hits.get(self.selected_hit).cloned() else {
            return;
        };
        if reveal {
            if let Some(path) = &hit.item.path {
                if self.dry_run {
                    self.log
                        .write(format!("ACTION reveal {}", path.display()));
                } else {
                    self.reveal(path);
                }
            }
            return;
        }
        self.note_query_use();
        self.launch(hit.item.action.clone());
        if !self.dry_run {
            let _ = self.service.activate(&hit);
        }
    }

    /// Remember the query that produced an activation, bounded and local.
    /// Recent searches are re-runs of an earlier query, so use their text when
    /// the box is empty.
    fn note_query_use(&mut self) {
        if self.dry_run || !self.service.catalog().history_enabled() {
            return;
        }
        let text = if !self.query.trim().is_empty() {
            self.query.clone()
        } else {
            match self.grouped.hits.get(self.selected_hit).map(|h| &h.item.action) {
                Some(Action::SetQuery(text)) => text.clone(),
                _ => String::new(),
            }
        };
        if text.trim().chars().count() >= 2 {
            self.service.catalog_mut().record_query(&text);
        }
    }

    fn clear_history(&mut self) {
        self.ensure_controls();
        self.service.catalog_mut().clear_history();
        self.notice = Some("history cleared".into());
        self.restart();
    }

    fn launch(&mut self, action: Action) {
        if let Action::SetQuery(text) = action {
            // Re-running a recent search only fills the box; it is safe even
            // in dry-run tests.
            self.log.write(format!("ACTION set-query {text}"));
            self.prime_query(&text);
            self.set_focus(Focus::Edit);
            return;
        }
        if self.dry_run {
            self.log.write(format!("ACTION launch {}", action.target()));
            return;
        }
        self.hide(false);
        self.run_action(&action);
    }

    fn run_action(&self, action: &Action) -> bool {
        let verb = wide("open");
        let target = match action {
            Action::OpenPath(path) => wide(&path.display().to_string()),
            Action::OpenUri(uri) => wide(uri),
            // Recent searches are handled by `launch`, never shell-executed.
            Action::SetQuery(_) => return false,
        };
        let result = unsafe {
            ShellExecuteW(
                self.hwnd,
                verb.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if result <= 32 {
            self.log
                .write(format!("ACTION failed {} ({result})", action.target()));
            return false;
        }
        self.log.write(format!("ACTION ok {}", action.target()));
        true
    }

    fn reveal(&self, path: &std::path::Path) {
        if path.is_dir() {
            self.run_action(&Action::OpenPath(path.to_path_buf()));
            return;
        }
        let program = wide("explorer.exe");
        let args = wide(&format!("/select,\"{}\"", path.display()));
        unsafe {
            ShellExecuteW(
                self.hwnd,
                std::ptr::null(),
                program.as_ptr(),
                args.as_ptr(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            );
        }
    }

    fn copy_text(&self, text: &str) -> bool {
        unsafe {
            if OpenClipboard(self.hwnd) == 0 {
                return false;
            }
            EmptyClipboard();
            let units: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = units.len() * 2;
            let mem = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if mem == 0 {
                CloseClipboard();
                return false;
            }
            let ptr = GlobalLock(mem) as *mut u16;
            if ptr.is_null() {
                GlobalFree(mem);
                CloseClipboard();
                return false;
            }
            std::ptr::copy_nonoverlapping(units.as_ptr(), ptr, units.len());
            GlobalUnlock(mem);
            if SetClipboardData(CF_UNICODETEXT, mem) == 0 {
                GlobalFree(mem);
                CloseClipboard();
                return false;
            }
            CloseClipboard();
            true
        }
    }

    fn copy_selected_path(&mut self) {
        let Some(hit) = self.grouped.hits.get(self.selected_hit) else {
            return;
        };
        let text = match &hit.item.action {
            Action::OpenPath(path) => path.display().to_string(),
            Action::OpenUri(uri) => uri.clone(),
            Action::SetQuery(query) => query.clone(),
        };
        self.copy_text(&text);
        self.notice = Some("copied".into());
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
    }

    fn escape(&mut self) {
        if self.actions.is_some() {
            self.actions = None;
            self.relayout();
            unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
        } else if self.focus() == Focus::List {
            self.set_focus(Focus::Edit);
        } else if !self.query.is_empty() {
            unsafe {
                let empty = wide("");
                SetWindowTextW(self.edit, empty.as_ptr());
            }
        } else {
            self.hide(true);
        }
    }

    fn on_key(&mut self, _target: HWND, vk: usize) -> bool {
        let focus = self.focus();
        let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
        let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
        match vk {
            VK_DOWN | VK_UP | VK_PRIOR | VK_NEXT if focus == Focus::Edit => {
                if self.grouped.hits.is_empty() {
                    return true;
                }
                self.set_focus(Focus::List);
                if vk == VK_DOWN {
                    self.set_selected_hit(self.selected_hit);
                }
                true
            }
            VK_DOWN if focus == Focus::List => {
                self.move_selection(1);
                true
            }
            VK_UP if focus == Focus::List => {
                self.move_selection(-1);
                true
            }
            VK_PRIOR if focus == Focus::List => {
                self.move_selection(-self.page_hits());
                true
            }
            VK_NEXT if focus == Focus::List => {
                self.move_selection(self.page_hits());
                true
            }
            VK_HOME if focus == Focus::List => {
                self.move_selection(isize::MIN);
                true
            }
            VK_END if focus == Focus::List => {
                self.move_selection(isize::MAX);
                true
            }
            VK_RETURN => {
                if self.actions.is_some() {
                    self.execute_selected_action();
                } else {
                    self.activate_selected(ctrl);
                }
                true
            }
            VK_TAB => {
                if self.grouped.hits.is_empty() {
                    return true;
                }
                if self.actions.is_none() {
                    self.open_actions(shift);
                } else {
                    self.cycle_action(if shift { -1 } else { 1 });
                }
                true
            }
            VK_ESCAPE => {
                self.escape();
                true
            }
            VK_LEFT if self.actions.is_some() => {
                self.cycle_action(-1);
                true
            }
            VK_RIGHT if self.actions.is_some() => {
                self.cycle_action(1);
                true
            }
            VK_F5 => {
                self.refresh_catalog();
                true
            }
            VK_BACK if ctrl && shift => {
                self.clear_history();
                true
            }
            VK_BACK if focus == Focus::List => {
                self.set_focus(Focus::Edit);
                unsafe { SendMessageW(self.edit, WM_CHAR, 8, 1) };
                true
            }
            VK_DELETE if focus == Focus::List => {
                // Deliberately no destructive action: a launcher must not
                // delete files from a list. Copy path instead.
                self.copy_selected_path();
                true
            }
            0x31..=0x34 if ctrl => {
                let mask = match vk {
                    0x31 => SourceMask::ALL,
                    0x32 => SourceMask::APPS,
                    0x33 => SourceMask::SETTINGS,
                    _ => SourceMask::FILES,
                };
                self.set_filter(mask);
                true
            }
            0x43 if ctrl && focus == Focus::List => {
                self.copy_selected_path();
                true
            }
            _ => false,
        }
    }

    fn page_hits(&self) -> isize {
        (self.layout.list.h() / self.row_h().max(1)).max(1) as isize
    }

    fn on_char(&mut self, target: HWND, ch: usize, lparam: isize) -> bool {
        if target == self.list {
            // Any character sent to the result list belongs in the search box.
            self.set_focus(Focus::Edit);
            unsafe { SendMessageW(self.edit, WM_CHAR, ch, lparam) };
            return true;
        }
        false
    }

    // ------------------------------------------------------------------
    // Tray
    // ------------------------------------------------------------------

    fn tray_data(&self) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW::default();
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = self.hwnd;
        data.uID = TRAY_ID;
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = WM_APP_TRAY;
        data.hIcon = self.tray_icon;
        let tip = wide("Search");
        data.szTip[..tip.len().min(128)].copy_from_slice(&tip[..tip.len().min(128)]);
        data
    }

    fn add_tray(&mut self) {
        if self.tray {
            return;
        }
        if self.tray_icon == 0 {
            self.tray_icon = create_tray_icon();
        }
        let data = self.tray_data();
        let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &data) } != 0;
        self.tray = ok;
        self.log.write(format!("TRAY add {}", if ok { "ok" } else { "failed" }));
    }

    fn remove_tray(&mut self) {
        if !self.tray {
            return;
        }
        let data = self.tray_data();
        unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
        self.tray = false;
    }

    fn tray_menu(&mut self) {
        self.tray_menu_open = true;
        self.suppress_blur = true;
        let mut point = POINT::default();
        unsafe {
            GetCursorPos(&mut point);
            SetForegroundWindow(self.hwnd);
            let menu = CreatePopupMenu();
            let show_label = wide(if self.visible { "Hide Search" } else { "Show Search" });
            AppendMenuW(menu, MF_STRING, 1, show_label.as_ptr());
            let refresh = wide("Refresh catalog");
            AppendMenuW(menu, MF_STRING, 2, refresh.as_ptr());
            let settings = wide("Edit settings…");
            AppendMenuW(menu, MF_STRING, 3, settings.as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            let clear = wide("Clear history");
            AppendMenuW(menu, MF_STRING, 4, clear.as_ptr());
            let exit = wide("Exit");
            AppendMenuW(menu, MF_STRING, 5, exit.as_ptr());
            let command = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_LEFTALIGN | TPM_TOPALIGN,
                point.x,
                point.y,
                0,
                self.hwnd,
                std::ptr::null(),
            );
            DestroyMenu(menu);
            match command {
                1 => self.toggle(),
                2 => self.refresh_catalog(),
                3 => self.open_config(),
                4 => self.clear_history(),
                5 => self.quit(),
                _ => {}
            }
            PostMessageW(self.hwnd, WM_NULL, 0, 0);
        }
        self.suppress_blur = false;
        self.tray_menu_open = false;
    }

    fn open_config(&mut self) {
        let Some(path) = &self.config_path else {
            return;
        };
        if !path.exists() {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(path, self.config.to_text());
        }
        self.run_action(&Action::OpenPath(path.clone()));
    }

    pub fn quit(&mut self) {
        self.quitting = true;
        self.cancel.cancel();
        unsafe {
            hotkeys::windows::let_go(self.hwnd as _, HOTKEY_ID);
        }
        self.remove_tray();
        if self.edit != 0 && self.config.include_history {
            let _ = self.service.catalog_mut().history.save();
        }
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }

    // ------------------------------------------------------------------
    // Tests / diagnostics
    // ------------------------------------------------------------------

    pub fn start_test(&mut self, script: PathBuf) -> Arc<AtomicBool> {
        let failed = Arc::new(AtomicBool::new(false));
        testscript::spawn(
            script,
            ScriptTarget { main: self.hwnd },
            self.log.clone(),
            Arc::clone(&failed),
        );
        failed
    }

    fn dump(&self, out: &mut StateDump) {
        out.count = self.grouped.hit_count();
        out.selected = self.selected_hit;
        out.query = self.query.clone();
        if let Some(first) = self.grouped.hits.first() {
            out.first_title = first.item.title.clone();
            out.first_source = first.source();
            out.first_path = first.item.path.clone();
        }
        out.first_file_title = self
            .grouped
            .hits
            .iter()
            .find(|hit| hit.source().is_file_like())
            .map(|hit| hit.item.title.clone())
            .unwrap_or_default();
        out.first_section = self
            .grouped
            .rows
            .iter()
            .find_map(|row| match row {
                Row::Hit { section, .. } => Some(section.label().to_string()),
                _ => None,
            })
            .unwrap_or_default();
        out.first_icon = if self
            .grouped
            .hits
            .first()
            .and_then(|hit| self.icons.get_for_hit(hit))
            .map(|entry| entry.icon != 0)
            .unwrap_or(false)
        {
            "shell".to_string()
        } else {
            "fallback".to_string()
        };
        out.sections = self
            .grouped
            .sections()
            .iter()
            .map(|(section, count)| format!("{}:{count}", section.label()))
            .collect::<Vec<_>>()
            .join(",");
        out.best = self.grouped.best.is_some();
        out.first_icon_tone = self
            .grouped
            .hits
            .first()
            .and_then(|hit| self.icons.tone_for_hit(hit))
            .map(|tone| format!("{tone:?}").to_ascii_lowercase())
            .unwrap_or_default();
        if let Some(hit) = self.grouped.hits.get(self.selected_hit) {
            out.selected_title = hit.item.title.clone();
            out.selected_icon = if self.icons.get_for_hit(hit).map(|e| e.icon != 0).unwrap_or(false) {
                "shell".to_string()
            } else {
                "fallback".to_string()
            };
            out.selected_icon_tone = self
                .icons
                .tone_for_hit(hit)
                .map(|tone| format!("{tone:?}").to_ascii_lowercase())
                .unwrap_or_default();
        }
        out.duplicate_hits = {
            let mut seen = std::collections::HashSet::new();
            self.grouped
                .rows
                .iter()
                .filter_map(|row| match row {
                    Row::Hit { index, .. } => Some(*index),
                    _ => None,
                })
                .filter(|index| !seen.insert(*index))
                .count()
        };
        out.row_h = self.row_h();
        out.dpi = self.dpi;
        out.file_status = self.file_status;
        out.file_source = self.file_source;
        out.file_scanned = self.file_scanned;
        out.actions = self.actions.as_ref().map(|a| a.choices.len()).unwrap_or(0);
        out.visible = self.visible;
        out.focus = if self.focus() == Focus::List { "list" } else { "edit" };
    }

    fn log_latency(&self) {
        let mut values = self.latencies.clone();
        if values.is_empty() {
            self.log.write("LATENCY no samples");
            return;
        }
        values.sort_unstable();
        let at = |p: f64| values[((values.len() as f64 - 1.0) * p).round() as usize];
        self.log.write(format!(
            "LATENCY n={} p50={}ms p95={}ms max={}ms last_file={}ms scanned={}",
            values.len(),
            at(0.50),
            at(0.95),
            values[values.len() - 1],
            self.file_elapsed_ms,
            self.file_scanned
        ));
    }

    pub(crate) fn record_latency(&mut self) {
        if let Some(started) = self.query_started.take() {
            self.latencies.push(started.elapsed().as_millis() as u64);
            if self.latencies.len() > 1000 {
                self.latencies.remove(0);
            }
        }
    }
}

fn source_rank(source: Source) -> u8 {
    match source {
        Source::Search => 0,
        Source::App => 1,
        Source::Setting => 2,
        Source::Folder => 3,
        Source::File => 4,
    }
}

fn post_update(hwnd: HWND, generation: u64, update: FileUpdate) {
    let payload = Box::new(SearchPayload { generation, update });
    let pointer = Box::into_raw(payload);
    let posted =
        unsafe { PostMessageW(hwnd, WM_APP_SEARCH, generation as usize, pointer as isize) } != 0;
    if !posted {
        unsafe { drop(Box::from_raw(pointer)) };
    }
}

pub(crate) fn detect_high_contrast() -> bool {
    let mut hc = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            std::mem::size_of::<HIGHCONTRASTW>() as u32,
            &mut hc as *mut _ as *mut std::ffi::c_void,
            0,
        )
    } != 0;
    ok && hc.dwFlags & HCF_HIGHCONTRASTON != 0
}

fn detect_theme(preference: ThemePref, high_contrast: bool) -> Theme {
    if high_contrast {
        return Theme::HighContrast;
    }
    match preference {
        ThemePref::Light => Theme::Light,
        ThemePref::Dark => Theme::Dark,
        ThemePref::Auto => {
            if system_uses_dark() == Some(true) {
                Theme::Dark
            } else {
                Theme::Light
            }
        }
    }
}

fn system_uses_dark() -> Option<bool> {
    let subkey = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let value = wide("AppsUseLightTheme");
    let mut data: u32 = 1;
    let mut size = std::mem::size_of::<u32>() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut data as *mut u32 as *mut std::ffi::c_void,
            &mut size,
        )
    };
    if result == 0 {
        Some(data == 0)
    } else {
        None
    }
}

/// Original tray icon drawn in code: a cobalt rounded seal with a white
/// magnifier. No binary assets are shipped.
fn create_tray_icon() -> HICON {
    const SIZE: usize = 32;
    unsafe {
        let screen = GetDC(0);
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE as i32,
            biHeight: -(SIZE as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let color = CreateDIBSection(screen, &bmi, 0, &mut bits, 0, 0);
        if color == 0 || bits.is_null() {
            ReleaseDC(0, screen);
            return 0;
        }
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u8, SIZE * SIZE * 4);
        for y in 0..SIZE {
            for x in 0..SIZE {
                let inside = inside_rounded(x as f32 + 0.5, y as f32 + 0.5, 2.0, 2.0, 30.0, 30.0, 7.0);
                if !inside {
                    continue;
                }
                let cx = 14.5f32;
                let cy = 14.5f32;
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                let ring = (d - 6.0).abs() <= 1.1;
                let handle = distance_to_segment(
                    x as f32 + 0.5,
                    y as f32 + 0.5,
                    18.5,
                    18.5,
                    23.0,
                    23.0,
                ) <= 1.4;
                let index = (y * SIZE + x) * 4;
                if ring || handle {
                    pixels[index] = 0xFF;
                    pixels[index + 1] = 0xFF;
                    pixels[index + 2] = 0xFF;
                    pixels[index + 3] = 0xFF;
                } else {
                    // Cobalt #1845F5 in BGRA.
                    pixels[index] = 0xF5;
                    pixels[index + 1] = 0x45;
                    pixels[index + 2] = 0x18;
                    pixels[index + 3] = 0xFF;
                }
            }
        }
        let mask_bytes = [0u8; SIZE * SIZE / 8];
        let mask = CreateBitmap(SIZE as i32, SIZE as i32, 1, 1, mask_bytes.as_ptr() as *const _);
        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&info);
        DeleteObject(color);
        DeleteObject(mask);
        ReleaseDC(0, screen);
        icon
    }
}

fn inside_rounded(x: f32, y: f32, left: f32, top: f32, right: f32, bottom: f32, radius: f32) -> bool {
    if x < left || x > right || y < top || y > bottom {
        return false;
    }
    let cx = x.clamp(left + radius, right - radius);
    let cy = y.clamp(top + radius, bottom - radius);
    (x - cx).powi(2) + (y - cy).powi(2) <= radius * radius
}

fn distance_to_segment(px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let length2 = dx * dx + dy * dy;
    if length2 == 0.0 {
        return ((px - x1).powi(2) + (py - y1).powi(2)).sqrt();
    }
    let t = (((px - x1) * dx + (py - y1) * dy) / length2).clamp(0.0, 1.0);
    let cx = x1 + t * dx;
    let cy = y1 + t * dy;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

// ---------------------------------------------------------------------------
// Message plumbing
// ---------------------------------------------------------------------------

pub unsafe fn app_from(hwnd: HWND) -> Option<*mut App> {
    let pointer = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if pointer == 0 {
        None
    } else {
        Some(pointer as *mut App)
    }
}

/// Called from the message loop before Translate/Dispatch.
pub unsafe fn pre_translate(main: HWND, msg: &MSG) -> bool {
    let Some(app) = app_from(main) else {
        return false;
    };
    let app = &mut *app;
    match msg.message {
        WM_KEYDOWN | WM_SYSKEYDOWN => app.on_key(msg.hwnd, msg.wParam),
        WM_CHAR => app.on_char(msg.hwnd, msg.wParam, msg.lParam),
        WM_MOUSEMOVE => {
            app.on_mouse_move(msg.hwnd, msg.lParam);
            false
        }
        WM_MOUSELEAVE => {
            app.set_hover(None, None);
            false
        }
        WM_MOUSEWHEEL => {
            app.on_wheel(((msg.wParam >> 16) as u16 as i16).into());
            true
        }
        _ => false,
    }
}

pub unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    message: u32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    let Some(app_ptr) = app_from(hwnd) else {
        return DefWindowProcW(hwnd, message, w_param, l_param);
    };
    let app = &mut *app_ptr;
    if app.test_mode && matches!(message,
        WM_APP_SYNC | WM_APP_DUMP | WM_APP_LATENCY | WM_APP_SCREENSHOT
        | WM_APP_FILTER | WM_APP_CLEAR_HISTORY
    ) {
        app.ensure_controls();
    }
    match message {
        WM_NULL => 0,
        WM_CLOSE => {
            if app.quitting {
                0
            } else {
                app.hide(true);
                0
            }
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }
        WM_SIZE => {
            app.relayout();
            0
        }
        WM_DPICHANGED => {
            let dpi = (w_param & 0xFFFF) as i32;
            app.dpi = dpi.max(48);
            app.icons.set_size(app.s(ICON));
            app.fonts = Fonts::create(app.dpi);
            unsafe {
                SendMessageW(app.edit, WM_SETFONT, app.fonts.input as usize, 1);
                SendMessageW(app.placeholder, WM_SETFONT, app.fonts.input as usize, 1);
            }
            let suggested = &*(l_param as *const RECT);
            unsafe {
                SetWindowPos(
                    hwnd,
                    0,
                    suggested.left,
                    suggested.top,
                    suggested.w(),
                    suggested.h(),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            app.relayout();
            // Re-measures the rows and asks for icons at the new size.
            app.sync_list();
            unsafe { InvalidateRect(hwnd, std::ptr::null(), 1) };
            0
        }
        WM_PAINT => {
            app.on_paint();
            0
        }
        WM_ERASEBKGND => 1,
        WM_LBUTTONDOWN => {
            let x = (l_param & 0xFFFF) as i16 as i32;
            let y = ((l_param >> 16) & 0xFFFF) as i16 as i32;
            if let Some(chip) = app.chip_at(x, y) {
                app.set_filter(super::paint::FILTERS[chip].1);
                app.set_focus(Focus::Edit);
            } else if app.layout.field.contains(x, y) {
                app.set_focus(Focus::Edit);
            }
            0
        }
        WM_COMMAND => {
            app.on_command(w_param, l_param);
            0
        }
        WM_DRAWITEM => {
            app.on_draw_item(l_param);
            0
        }
        WM_MEASUREITEM => {
            let measure = &mut *(l_param as *mut MEASUREITEMSTRUCT);
            if measure.CtlID == LIST_ID as u32 {
                let row = measure.itemID as usize;
                measure.itemHeight = app.row_height(row) as u32;
            }
            0
        }
        WM_CTLCOLOREDIT => {
            let hdc = w_param as HDC;
            unsafe {
                SetTextColor(hdc, app.palette.text);
                SetBkColor(hdc, app.palette.input_bg);
            }
            app.edit_brush
        }
        WM_CTLCOLORLISTBOX => {
            let hdc = w_param as HDC;
            unsafe {
                SetTextColor(hdc, app.palette.text);
                SetBkColor(hdc, app.palette.bg);
            }
            app.list_brush
        }
        WM_CTLCOLORSTATIC => {
            let hdc = w_param as HDC;
            unsafe {
                SetBkMode(hdc, TRANSPARENT);
                SetTextColor(hdc, app.palette.muted);
            }
            app.edit_brush
        }
        WM_HOTKEY => {
            app.toggle();
            0
        }
        WM_ACTIVATE => {
            let state = (w_param & 0xFFFF) as u32;
            if state == WA_INACTIVE
                && app.visible
                && app.config.hide_on_blur
                && !app.suppress_blur
                && !app.tray_menu_open
            {
                app.hide(false);
            }
            0
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED => {
            app.apply_theme();
            app.relayout();
            0
        }
        WM_NCHITTEST => {
            let x = (l_param & 0xFFFF) as i16 as i32;
            let y = ((l_param >> 16) & 0xFFFF) as i16 as i32;
            let mut point = POINT { x, y };
            unsafe { ScreenToClient(hwnd, &mut point) };
            if point.y < app.s(8) {
                return HTCAPTION;
            }
            DefWindowProcW(hwnd, message, w_param, l_param)
        }
        WM_APP_SEARCH => {
            let payload = unsafe { *Box::from_raw(l_param as *mut SearchPayload) };
            app.apply_update(payload);
            0
        }
        WM_APP_ICON => {
            let ready = unsafe { *Box::from_raw(l_param as *mut IconReady) };
            if !app.icons.accept(ready) { return 0; }
            unsafe {
                InvalidateRect(app.list, std::ptr::null(), 0);
                InvalidateRect(app.hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_APP_SHOW => {
            app.show();
            0
        }
        WM_APP_TRAY => {
            match (l_param & 0xFFFF) as u32 {
                WM_LBUTTONUP => app.toggle(),
                WM_RBUTTONUP | WM_CONTEXTMENU => app.tray_menu(),
                _ => {}
            }
            0
        }
        WM_APP_SYNC => {
            if app.offscreen { return if app.focus_state == Focus::List { app.list } else { app.edit }; }
            let focused = unsafe { GetFocus() };
            if focused == 0 {
                app.edit
            } else {
                focused
            }
        }
        WM_APP_DUMP => {
            let dump = &mut *(l_param as *mut StateDump);
            app.dump(dump);
            0
        }
        WM_APP_LATENCY => {
            app.log_latency();
            0
        }
        WM_APP_SCREENSHOT => {
            let path = take_wide(l_param as *const u16);
            if let Some(path) = path {
                match app.save_screenshot(std::path::Path::new(&path)) {
                    Ok(()) => app.log.write(format!("SCREENSHOT {path}")),
                    Err(error) => app.log.write(format!("SCREENSHOT failed {path}: {error}")),
                }
            }
            0
        }
        WM_APP_FILTER => {
            let mask = match w_param {
                1 => SourceMask::APPS,
                2 => SourceMask::SETTINGS,
                3 => SourceMask::FILES,
                _ => SourceMask::ALL,
            };
            app.set_filter(mask);
            0
        }
        WM_APP_CLEAR_HISTORY => {
            app.clear_history();
            0
        }
        WM_APP_TEST_QUIT => {
            app.quit();
            0
        }
        other if other == hotkeys::windows::changed() => {
            app.register_hotkey();
            0
        }
        other if other == app.taskbar_created => {
            app.tray = false;
            app.add_tray();
            0
        }
        _ => DefWindowProcW(hwnd, message, w_param, l_param),
    }
}

/// Copy a caller-owned NUL-terminated UTF-16 string while it is still valid
/// (only during the synchronous SendMessage).
unsafe fn take_wide(pointer: *const u16) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    let mut length = 0usize;
    while *pointer.add(length) != 0 {
        length += 1;
        if length > 32768 {
            return None;
        }
    }
    let slice = std::slice::from_raw_parts(pointer, length);
    Some(String::from_utf16_lossy(slice))
}

impl App {
    fn on_command(&mut self, w_param: WPARAM, l_param: LPARAM) {
        let code = ((w_param >> 16) & 0xFFFF) as u16;
        let control = l_param as HWND;
        if control == self.edit && code == EN_CHANGE {
            let len = unsafe { GetWindowTextLengthW(self.edit) };
            let mut buffer = vec![0u16; (len + 1) as usize];
            unsafe {
                GetWindowTextW(self.edit, buffer.as_mut_ptr(), buffer.len() as i32);
            }
            let text = String::from_utf16_lossy(&buffer[..len as usize]);
            self.set_query(text);
            return;
        }
        if control == self.list {
            match code {
                LBN_SELCHANGE => {
                    let row = unsafe { SendMessageW(self.list, LB_GETCURSEL, 0, 0) } as usize;
                    match self.grouped.rows.get(row) {
                        Some(Row::Hit { index, .. }) => {
                            if *index != self.selected_hit {
                                self.selected_hit = *index;
                                if self.actions.is_some() {
                                    self.rebuild_actions();
                                }
                                unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
                            }
                        }
                        Some(Row::Header { .. }) => {
                            // Headers are not selectable: snap to the next hit
                            // (or the previous one at the end of the list).
                            let target = self
                                .grouped
                                .next_hit_row(row + 1)
                                .or_else(|| self.grouped.prev_hit_row(row.saturating_sub(1)));
                            match target.and_then(|r| self.grouped.hit_of_row(r)) {
                                Some(index) => self.set_selected_hit(index),
                                None => {
                                    if let Some(row) = self.grouped.row_of_hit(self.selected_hit) {
                                        unsafe { SendMessageW(self.list, LB_SETCURSEL, row, 0) };
                                    }
                                }
                            }
                        }
                        None => {}
                    }
                }
                LBN_DBLCLK => self.activate_selected(false),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_scales_with_dpi() {
        let at96 = Layout::compute(760, 520, 96, false);
        let at144 = Layout::compute(760, 520, 144, false);
        assert!(at144.edit.h() > at96.edit.h());
        assert!(at144.list.top > at96.list.top);
        assert_eq!(at96.footer.h(), 40);
        assert_eq!(at144.footer.h(), 60);
    }

    #[test]
    fn action_strip_reduces_list_height() {
        let closed = Layout::compute(760, 520, 96, false);
        let open = Layout::compute(760, 520, 96, true);
        assert!(open.list.h() < closed.list.h());
        assert!(open.list.top > closed.list.top);
    }

    #[test]
    fn layout_survives_tiny_windows() {
        let tiny = Layout::compute(120, 80, 96, true);
        assert!(tiny.list.h() >= 40);
        assert!(tiny.edit.w() >= 80);
    }

    #[test]
    fn tray_icon_geometry_helpers() {
        assert!(inside_rounded(16.0, 16.0, 2.0, 2.0, 30.0, 30.0, 7.0));
        assert!(!inside_rounded(2.0, 2.0, 2.0, 2.0, 30.0, 30.0, 7.0));
        assert_eq!(distance_to_segment(0.0, 0.0, 0.0, 0.0, 0.0, 0.0), 0.0);
        assert!((distance_to_segment(0.0, 1.0, 0.0, 0.0, 0.0, 2.0) - 0.0).abs() < 1e-6);
    }

    #[test]
    fn source_rank_prefers_apps() {
        assert!(source_rank(Source::App) < source_rank(Source::Setting));
        assert!(source_rank(Source::Setting) < source_rank(Source::File));
    }
}
