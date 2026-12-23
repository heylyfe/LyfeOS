#![allow(unsafe_code)]

mod actions;
mod dialogs;
mod events;
mod input;
mod render;

use crate::theme::SketchColors;
use crate::{
    default_brush_dir, default_recovery_dir, load_auto, load_brush, load_settings, open_recovery,
    write_builtin_brushes, Autosave, Brush, BrushEngine, ColourState, Document, DocumentAction,
    LoadedSettings, PaintContext, Point, RecoveryStore, Rect, Resampling, Selection, Symmetry,
    View,
};
use design_tokens::ui::win32::window_icons;
use design_tokens::ui::IconKind;
use std::error::Error;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::time::SystemTime;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, EndPaint, InvalidateRect, UpdateWindow, PAINTSTRUCT,
};
use windows_sys::Win32::System::Console::FreeConsole;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_R, VK_SPACE};
use windows_sys::Win32::UI::Input::Pointer::EnableMouseInPointer;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TOP_HEIGHT: i32 = 32;
const STATUS_HEIGHT: i32 = 24;
const TOOLBAR_WIDTH: i32 = 48;
const PANEL_WIDTH: i32 = 280;
const AUTOSAVE_TIMER: usize = 41;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tool {
    Brush,
    Eraser,
    Fill,
    Eyedropper,
    RectangleSelect,
    EllipseSelect,
    Move,
    Lasso,
    Wand,
    Line,
    Rectangle,
    Ellipse,
    Polyline,
}

impl Tool {
    pub fn name(self) -> &'static str {
        match self {
            Self::Brush => "Brush",
            Self::Eraser => "Eraser",
            Self::Fill => "Fill",
            Self::Eyedropper => "Eyedropper",
            Self::RectangleSelect => "Rectangle select",
            Self::EllipseSelect => "Ellipse select",
            Self::Move => "Move selection",
            Self::Lasso => "Lasso",
            Self::Wand => "Magic wand",
            Self::Line => "Line",
            Self::Rectangle => "Rectangle",
            Self::Ellipse => "Ellipse",
            Self::Polyline => "Polyline",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Action {
    New,
    Open,
    Save,
    Export,
    Undo,
    Redo,
    Fit,
    Symmetry,
    SelectMenu,
    Tool(Tool),
    Brush(usize),
    BrushSize(i32),
    Smoothing,
    Lazy,
    Gap,
    Tolerance,
    FillSample,
    ShapeFill,
    Colour(crate::Hsv),
    Hex,
    Swap,
    PaletteImport,
    PaletteExport,
    Recent(usize),
    LayerSelect(u64),
    LayerAdd,
    LayerGroup,
    LayerDuplicate,
    LayerDelete,
    LayerUp,
    LayerDown,
    LayerMerge,
    LayerFlatten,
    LayerVisible,
    LayerLock,
    LayerAlpha,
    LayerClip,
    LayerRename,
    LayerBlend,
    LayerOpacity(i32),
    SelectAll,
    SelectNone,
    SelectInvert,
    Feather,
    RotateSelection,
    ScaleSelection,
    FlipSelectionH,
    FlipSelectionV,
    Resampling,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Drag {
    None,
    Brush,
    Shape,
    Move,
    RectangleSelect,
    EllipseSelect,
    Lasso,
    Polyline,
    Pan,
    Rotate,
}

pub(super) struct App {
    pub hwnd: HWND,
    pub document: Document,
    pub settings: LoadedSettings,
    pub colors: SketchColors,
    pub colours: ColourState,
    pub view: View,
    pub tool: Tool,
    pub brushes: Vec<Brush>,
    pub brush_index: usize,
    pub brush_scroll: usize,
    pub symmetry: Symmetry,
    pub action: Option<DocumentAction>,
    pub context: Option<PaintContext>,
    pub engine: Option<BrushEngine>,
    pub drag: Drag,
    pub drag_start: Point,
    pub drag_current: Point,
    pub points: Vec<Point>,
    pub original_selection: Option<Selection>,
    pub start_rotation: f64,
    pub pending_dirty: Vec<Rect>,
    pub ui_dirty: bool,
    pub panels: bool,
    pub source_path: Option<PathBuf>,
    pub recovery_dir: PathBuf,
    pub autosave: Autosave,
    pub timer_armed: bool,
    pub status: String,
    pub fill_gap: u32,
    pub tolerance: f64,
    pub fill_sample: crate::FillSample,
    pub shape_fill: bool,
    pub outline_width: f32,
    pub resampling: Resampling,
    pub space_down: bool,
    pub r_down: bool,
    pub setting_symmetry_centre: bool,
    pub layer_scroll: usize,
    pub width: i32,
    pub height: i32,
    pub last_input: Option<(Point, u32)>,
    pub fit_on_size: bool,
    /// Not in a file of the user's yet; a recovery snapshot does not count.
    pub unsaved: bool,
}

impl App {
    fn new(
        document: Document,
        settings: LoadedSettings,
        brushes: Vec<Brush>,
        source_path: Option<PathBuf>,
        recovery_dir: PathBuf,
    ) -> Self {
        let colors = SketchColors::from_tokens(settings.theme.resolve(None));
        Self {
            hwnd: null_mut(),
            document,
            settings,
            colors,
            colours: ColourState::default(),
            view: View::default(),
            tool: Tool::Brush,
            brushes,
            brush_index: 0,
            brush_scroll: 0,
            symmetry: Symmetry::None,
            action: None,
            context: None,
            engine: None,
            drag: Drag::None,
            drag_start: Point::default(),
            drag_current: Point::default(),
            points: Vec::new(),
            original_selection: None,
            start_rotation: 0.0,
            pending_dirty: Vec::new(),
            ui_dirty: true,
            panels: true,
            source_path,
            recovery_dir,
            autosave: Autosave::new(settings.sketch.autosave_seconds),
            timer_armed: false,
            status: "Ready".to_owned(),
            fill_gap: 0,
            tolerance: 32.0,
            fill_sample: crate::FillSample::CurrentLayer,
            shape_fill: false,
            outline_width: 1.0,
            resampling: Resampling::Nearest,
            space_down: false,
            r_down: false,
            setting_symmetry_centre: false,
            layer_scroll: 0,
            width: 1400,
            height: 900,
            last_input: None,
            fit_on_size: true,
            unsaved: false,
        }
    }

    pub fn brush(&self) -> Brush {
        self.brushes
            .get(self.brush_index)
            .cloned()
            .unwrap_or_default()
    }

    pub fn viewport(&self) -> (i32, i32, u32, u32) {
        let left = if self.panels { TOOLBAR_WIDTH } else { 0 };
        let right = if self.panels { PANEL_WIDTH } else { 0 };
        (
            left,
            TOP_HEIGHT,
            (self.width - left - right).max(1) as u32,
            (self.height - TOP_HEIGHT - STATUS_HEIGHT).max(1) as u32,
        )
    }

    pub fn canvas_point(&self, client: Point) -> Point {
        let (left, top, width, height) = self.viewport();
        self.view.screen_to_canvas(
            Point::new(client.x - f64::from(left), client.y - f64::from(top)),
            self.document.width(),
            self.document.height(),
            width,
            height,
        )
    }

    pub fn invalidate(&self, rect: Rect) {
        if rect.is_empty() {
            return;
        }
        let native = RECT {
            left: rect.x,
            top: rect.y,
            right: rect.right(),
            bottom: rect.bottom(),
        };
        unsafe {
            InvalidateRect(self.hwnd, &native, 0);
        }
    }

    pub fn queue_ui(&mut self) {
        self.ui_dirty = true;
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }

    pub fn queue_full(&mut self) {
        let (left, top, width, height) = self.viewport();
        let rect = Rect::new(left, top, width, height);
        self.pending_dirty.push(rect);
        self.invalidate(rect);
    }

    pub fn queue_document_dirty(&mut self) {
        let (left, top, canvas_width, canvas_height) = self.viewport();
        let dirty = self.document.take_dirty();
        for rect in dirty {
            let screen = self.view.screen_bounds(
                rect,
                self.document.width(),
                self.document.height(),
                canvas_width,
                canvas_height,
            );
            let screen = Rect::new(screen.x + left, screen.y + top, screen.width, screen.height);
            self.pending_dirty.push(screen);
            self.invalidate(screen);
        }
    }

    pub fn name(&self) -> String {
        let name = self.source_path.as_ref().and_then(|path| path.file_name());
        name.map_or("Untitled".to_owned(), |name| {
            name.to_string_lossy().into_owned()
        })
    }

    pub fn update_title(&self) {
        let mark = if self.unsaved { "*" } else { "" };
        let title = dialogs::wide(&format!("{}{mark} — Sketch", self.name()));
        unsafe {
            SetWindowTextW(self.hwnd, title.as_ptr());
        }
    }

    pub fn mark_changed(&mut self) {
        if !self.unsaved {
            self.unsaved = true;
            self.update_title();
        }
        self.queue_document_dirty();
        self.queue_ui();
        let now = SystemTime::now();
        match self
            .autosave
            .maybe_save(&mut self.document, &self.recovery_dir, now)
        {
            Ok(_) => {}
            Err(error) => self.status = format!("Recovery error: {error}"),
        }
        if self.document.is_changed() && !self.timer_armed {
            self.arm_autosave();
        }
    }

    pub fn arm_autosave(&mut self) {
        let milliseconds = self
            .settings
            .sketch
            .autosave_seconds
            .saturating_mul(1000)
            .min(u32::MAX as u64) as u32;
        unsafe {
            SetTimer(self.hwnd, AUTOSAVE_TIMER, milliseconds, None);
        }
        self.timer_armed = true;
    }

    pub fn disarm_autosave(&mut self) {
        if self.timer_armed {
            unsafe {
                KillTimer(self.hwnd, AUTOSAVE_TIMER);
            }
            self.timer_armed = false;
        }
    }

    pub fn timer(&mut self) {
        self.disarm_autosave();
        let result =
            self.autosave
                .maybe_save(&mut self.document, &self.recovery_dir, SystemTime::now());
        match result {
            Ok(true) => self.status = "Recovery snapshot saved".to_owned(),
            Ok(false) if self.document.is_changed() => self.arm_autosave(),
            Ok(false) => {}
            Err(error) => self.status = format!("Recovery error: {error}"),
        }
        self.queue_ui();
    }

    pub fn commit(&mut self, label: &str) {
        let Some(action) = self.action.take() else {
            return;
        };
        match self.document.commit_action(action, label) {
            Ok(true) => self.mark_changed(),
            Ok(false) => {}
            Err(error) => self.status = error.to_string(),
        }
        self.context = None;
        self.engine = None;
        self.original_selection = None;
        self.queue_ui();
    }

    pub fn cancel_active(&mut self) {
        if let Some(action) = self.action.take() {
            self.document.cancel_action(action);
        }
        self.context = None;
        self.engine = None;
        self.original_selection = None;
        self.drag = Drag::None;
        self.queue_full();
    }

    pub fn set_document(&mut self, document: Document, path: Option<PathBuf>) {
        self.cancel_active();
        self.document = document;
        self.source_path = path;
        self.unsaved = false;
        self.disarm_autosave();
        self.update_title();
        self.view = View::default();
        self.view.fit(
            self.document.width(),
            self.document.height(),
            self.viewport().2,
            self.viewport().3,
        );
        self.status = "Document opened".to_owned();
        self.queue_full();
        self.queue_ui();
    }

    pub fn current_layer(&self) -> Option<crate::Layer> {
        self.document.active_layer().cloned()
    }
}

pub fn run_windows(file: Option<PathBuf>) -> Result<(), Box<dyn Error>> {
    let result = run_window(file);
    if let Err(error) = &result {
        // There is no console to say it on.
        dialogs::message(null_mut(), &format!("Sketch cannot start: {error}"), true);
    }
    result
}

fn run_window(file: Option<PathBuf>) -> Result<(), Box<dyn Error>> {
    unsafe {
        FreeConsole();
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        EnableMouseInPointer(1);
    }
    let settings = load_settings()?;
    let recovery_dir = default_recovery_dir()?;
    let brush_dir = default_brush_dir()?;
    write_builtin_brushes(&brush_dir).map_err(std::io::Error::other)?;
    let mut paths = std::fs::read_dir(&brush_dir)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("json"))
        .collect::<Vec<_>>();
    paths.sort();
    let mut brushes = paths
        .iter()
        .filter_map(|path| load_brush(path).ok())
        .collect::<Vec<_>>();
    if brushes.is_empty() {
        brushes = crate::BUILTIN_BRUSHES
            .iter()
            .filter_map(|name| crate::builtin_brush(name))
            .collect();
    }
    let mut document = Document::new(1024, 1024)?;
    let mut source_path = None;
    let recovery = RecoveryStore::new(&recovery_dir);
    let mut recovered = false;
    if recovery.pending() {
        let answer = unsafe {
            MessageBoxW(
                null_mut(),
                dialogs::wide("A recovery snapshot is available. Open it?").as_ptr(),
                dialogs::wide("Sketch recovery").as_ptr(),
                MB_YESNO | MB_ICONQUESTION,
            )
        };
        if answer == IDYES {
            match open_recovery(&recovery_dir, settings.sketch.memory_cap_bytes) {
                Ok(Some(recovered_document)) => {
                    document = recovered_document;
                    recovered = true;
                }
                Ok(None) => {}
                Err(error) => dialogs::message(null_mut(), &error.to_string(), true),
            }
        } else {
            recovery.dismiss()?;
        }
    }
    if let Some(path) = file {
        if !recovered {
            match load_auto(&path, settings.sketch.memory_cap_bytes) {
                Ok(opened) => {
                    document = opened;
                    source_path = Some(path);
                }
                Err(error) => {
                    let text = format!("Could not open {}: {error}", path.display());
                    dialogs::message(null_mut(), &text, true);
                }
            }
        }
    }
    let mut app = Box::new(App::new(
        document,
        settings,
        brushes,
        source_path,
        recovery_dir,
    ));
    app.unsaved = recovered;
    unsafe {
        let instance = GetModuleHandleW(null());
        let class_name = dialogs::wide("SketchWindowClass");
        let (icon, small_icon) = window_icons(IconKind::Sketch);
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(window_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: small_icon,
        };
        if RegisterClassExW(&class) == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let title = dialogs::wide("Sketch");
        let raw = Box::into_raw(app);
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1400,
            900,
            null_mut(),
            null_mut(),
            instance,
            raw.cast::<c_void>(),
        );
        if hwnd.is_null() {
            drop(Box::from_raw(raw));
            return Err(std::io::Error::last_os_error().into());
        }
        (*raw).update_title();
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        let mut message: MSG = zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        let create = &*(lparam as *const CREATESTRUCTW);
        let app = create.lpCreateParams as *mut App;
        (*app).hwnd = hwnd;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, app as isize);
        return 1;
    }
    let pointer = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App;
    if pointer.is_null() {
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    let app = &mut *pointer;
    match message {
        WM_PAINT => {
            let mut paint: PAINTSTRUCT = zeroed();
            let hdc = BeginPaint(hwnd, &mut paint);
            render::paint(app, hdc);
            EndPaint(hwnd, &paint);
            0
        }
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            app.width = (lparam as u16) as i32;
            app.height = ((lparam >> 16) as u16) as i32;
            if app.fit_on_size {
                let (_, _, width, height) = app.viewport();
                app.view
                    .fit(app.document.width(), app.document.height(), width, height);
                app.fit_on_size = false;
            }
            app.queue_full();
            app.queue_ui();
            0
        }
        WM_CLOSE => {
            if app.may_leave() {
                DestroyWindow(hwnd);
            }
            0
        }
        // Windows shuts down: keep the work for the next start.
        WM_QUERYENDSESSION => {
            // Unchanged since the last snapshot means that one is still good.
            if app.unsaved && app.document.is_changed() {
                let store = RecoveryStore::new(&app.recovery_dir);
                if let Err(error) = store.save(&app.document, SystemTime::now()) {
                    app.status = format!("Recovery error: {error}");
                }
            }
            1
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(pointer));
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if app.key_down(wparam as u16, message == WM_SYSKEYDOWN) {
                0
            } else {
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
        }
        WM_KEYUP | WM_SYSKEYUP => {
            app.key_up(wparam as u16);
            0
        }
        // Alt+Tab with a key held: its key-up goes to the other window.
        WM_KILLFOCUS => {
            app.key_up(VK_SPACE);
            app.key_up(VK_R);
            0
        }
        WM_POINTERDOWN => {
            let events = input::pointer_events(hwnd, wparam);
            if let Some(event) = events.last().copied() {
                app.pointer_down(event);
            }
            0
        }
        WM_POINTERUPDATE => {
            for event in input::pointer_events(hwnd, wparam) {
                app.pointer_move(event);
            }
            0
        }
        WM_POINTERUP => {
            let events = input::pointer_events(hwnd, wparam);
            for event in events.iter().copied() {
                app.pointer_move(event);
            }
            if let Some(event) = events.last().copied() {
                app.pointer_up(event);
            }
            0
        }
        WM_POINTERWHEEL => {
            let events = input::pointer_events(hwnd, wparam);
            if let Some(event) = events.last().copied() {
                app.zoom_at(event.client, input::wheel_delta(wparam));
            }
            0
        }
        WM_TIMER if wparam == AUTOSAVE_TIMER => {
            app.timer();
            0
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

pub(super) fn native_rect(rect: Rect) -> RECT {
    RECT {
        left: rect.x,
        top: rect.y,
        right: rect.right(),
        bottom: rect.bottom(),
    }
}

pub(super) fn client_to_screen(hwnd: HWND, point: Point) -> Point {
    let mut native = POINT {
        x: point.x as i32,
        y: point.y as i32,
    };
    unsafe {
        ClientToScreen(hwnd, &mut native);
    }
    Point::new(f64::from(native.x), f64::from(native.y))
}
