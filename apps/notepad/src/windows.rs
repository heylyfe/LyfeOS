//! Thin Windows front-end behind the [`Frontend`] trait.
//!
//! Status: **compile-checked only**. It is built for `x86_64-pc-windows-msvc`
//! in CI and cross-checked from Linux, but it has not run on physical
//! Windows hardware in this environment. Interactive behavior (focus, DPI,
//! Narrator, IME) is a validation item for the owner test.
//!
//! Scope is deliberately thin because the shared UI framework evaluation
//! (PR #24, `docs/design/UI-FRAMEWORK-EVALUATION.md`) has not selected a
//! framework. This shell:
//!
//! - opens files from the command line (Explorer "Open with") and via
//!   drag-and-drop, and restores the previous session after a crash;
//! - shows the active tab's text in a read-only multiline control (the
//!   first 64 KiB of the scanned region) — interactive editing in the
//!   window is intentionally NOT implemented here, because all editing
//!   logic belongs to the tested headless core, not to a UI toolkit;
//! - shows a status bar with the visible encoding indicator, line endings,
//!   line/column, language and modified flag from the core's status model;
//! - saves the active tab atomically with Ctrl+S, cycles tabs with
//!   Ctrl+Tab, and advances the background scan of large files on a timer;
//! - uses solid design-token colors (no glass, no blur, no animation).
//!
//! Hand-written FFI with zero external crates, following `apps/explorer`.

#![allow(non_snake_case, non_camel_case_types, dead_code)]
// Win32 type and constant names mirror the Microsoft documentation on
// purpose, so they stay auditable against the SDK docs.
#![allow(clippy::upper_case_acronyms)]

mod graph;

use crate::editor::App;
use crate::frontend::{Frontend, FrontendError};
use crate::theme::Theme;
use std::ffi::c_void;
use std::path::PathBuf;

type Bool = i32;
type Handle = *mut c_void;
type HWND = Handle;
type HINSTANCE = Handle;
type HICON = Handle;
type HCURSOR = Handle;
type HBRUSH = Handle;
type HFONT = Handle;
type HDROP = Handle;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;
type COLORREF = u32;

const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_SETTEXT: u32 = 0x000C;
const WM_SETFONT: u32 = 0x0030;
const WM_KEYDOWN: u32 = 0x0100;
const WM_TIMER: u32 = 0x0113;
const WM_DROPFILES: u32 = 0x0233;
const WM_NCDESTROY: u32 = 0x0081;
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_VSCROLL: u32 = 0x0020_0000;
const WS_HSCROLL: u32 = 0x0010_0000;
const ES_MULTILINE: u32 = 0x0004;
const ES_READONLY: u32 = 0x0800;
const ES_AUTOVSCROLL: u32 = 0x0040;
const SW_SHOW: i32 = 5;
const GWLP_USERDATA: i32 = -21;
const VK_TAB: i32 = 0x09;
const VK_CONTROL: i32 = 0x11;
const VK_S: i32 = 0x53;
const VK_G: i32 = 0x47;
const VK_V: i32 = 0x56;
const DEFAULT_GUI_FONT: i32 = 17;
const TIMER_ID: usize = 1;
const TIMER_MS: u32 = 400;
const STATUS_HEIGHT: i32 = 24;
const MAX_VIEW_BYTES: usize = 64 * 1024;

#[repr(C)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: u32,
    wParam: WPARAM,
    lParam: LPARAM,
    time: u32,
    pt: POINT,
}

type WNDPROC = Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>;

#[repr(C)]
struct WNDCLASSW {
    style: u32,
    lpfnWndProc: WNDPROC,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: HINSTANCE,
    hIcon: HICON,
    hCursor: HCURSOR,
    hbrBackground: HBRUSH,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(module: *const u16) -> HINSTANCE;
    fn GetLastError() -> u32;
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(class: *const WNDCLASSW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: HWND,
        menu: Handle,
        instance: HINSTANCE,
        param: *mut c_void,
    ) -> HWND;
    fn DefWindowProcW(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> Bool;
    fn TranslateMessage(msg: *const MSG) -> Bool;
    fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    fn PostQuitMessage(code: i32);
    fn ShowWindow(hwnd: HWND, cmd: i32) -> Bool;
    fn UpdateWindow(hwnd: HWND) -> Bool;
    fn GetClientRect(hwnd: HWND, rect: *mut RECT) -> Bool;
    fn SetTimer(hwnd: HWND, id: usize, elapse: u32, proc: *const c_void) -> usize;
    fn KillTimer(hwnd: HWND, id: usize) -> Bool;
    fn GetKeyState(key: i32) -> i16;
    fn SendMessageW(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    fn SetWindowLongPtrW(hwnd: HWND, index: i32, value: isize) -> isize;
    fn GetWindowLongPtrW(hwnd: HWND, index: i32) -> isize;
    fn MessageBoxW(hwnd: HWND, text: *const u16, caption: *const u16, kind: u32) -> i32;
    fn GetStockObject(index: i32) -> Handle;
    fn DragAcceptFiles(hwnd: HWND, accept: Bool);
    fn DragQueryFileW(drop: HDROP, index: u32, buffer: *mut u16, len: u32) -> u32;
    fn DragFinish(drop: HDROP);
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateSolidBrush(color: COLORREF) -> HBRUSH;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn colorref(rgb: design_tokens::Rgb) -> COLORREF {
    (rgb.r as u32) | ((rgb.g as u32) << 8) | ((rgb.b as u32) << 16)
}

/// UI state shared with the window procedure while `run` executes.
struct UiState {
    app: *mut App,
    edit: HWND,
    status: HWND,
}

/// The thin Win32 front-end.
pub struct Win32Frontend;

impl Win32Frontend {
    pub fn new() -> Self {
        Self
    }
}

impl Default for Win32Frontend {
    fn default() -> Self {
        Self::new()
    }
}

impl Frontend for Win32Frontend {
    fn run(&mut self, app: &mut App) -> Result<(), FrontendError> {
        // SAFETY: single-threaded UI; the window procedure runs on this
        // thread inside the message loop below, and `app` outlives it.
        unsafe { run_window(app) }
    }
}

unsafe fn run_window(app: &mut App) -> Result<(), FrontendError> {
    let instance = GetModuleHandleW(std::ptr::null());
    if instance.is_null() {
        return Err(FrontendError::Message("GetModuleHandleW failed".into()));
    }
    let theme = Theme::dark();
    let background = CreateSolidBrush(colorref(theme.background()));
    let class_name = wide("LyfeOSNotepadWindow");
    let mut class: WNDCLASSW = std::mem::zeroed();
    class.lpfnWndProc = Some(window_proc);
    class.hInstance = instance;
    class.hbrBackground = background;
    class.lpszClassName = class_name.as_ptr();
    class.hCursor = GetStockObject(32512); // IDC_ARROW
    if RegisterClassW(&class) == 0 {
        return Err(FrontendError::Message(format!(
            "RegisterClassW failed: {}",
            GetLastError()
        )));
    }
    let title = wide("Notepad");
    let hwnd = CreateWindowExW(
        0,
        class_name.as_ptr(),
        title.as_ptr(),
        WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        0x8000_0000u32 as i32,
        0x8000_0000u32 as i32,
        900,
        600,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        instance,
        std::ptr::null_mut(),
    );
    if hwnd.is_null() {
        return Err(FrontendError::Message(format!(
            "CreateWindowExW failed: {}",
            GetLastError()
        )));
    }
    let mut state = Box::new(UiState {
        app: app as *mut App,
        edit: std::ptr::null_mut(),
        status: std::ptr::null_mut(),
    });
    // Create child controls now that the state pointer is stable.
    state.edit = create_edit(hwnd, instance);
    state.status = create_status(hwnd, instance);
    let font = GetStockObject(DEFAULT_GUI_FONT);
    SendMessageW(state.edit, WM_SETFONT, font as WPARAM, 0);
    SendMessageW(state.status, WM_SETFONT, font as WPARAM, 0);
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
    DragAcceptFiles(hwnd, 1);
    SetTimer(hwnd, TIMER_ID, TIMER_MS, std::ptr::null());
    refresh(hwnd);
    ShowWindow(hwnd, SW_SHOW);
    UpdateWindow(hwnd);

    let mut msg: MSG = std::mem::zeroed();
    loop {
        let result = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
        if result == -1 {
            return Err(FrontendError::Message(format!(
                "GetMessageW failed: {}",
                GetLastError()
            )));
        }
        if result == 0 {
            break;
        }
        let command_key = msg.message == WM_KEYDOWN
            && GetKeyState(VK_CONTROL) < 0
            && (msg.wParam == VK_S as usize
                || msg.wParam == VK_TAB as usize
                || msg.wParam == VK_G as usize
                || msg.wParam == VK_V as usize);
        if command_key {
            msg.hwnd = hwnd;
            DispatchMessageW(&msg);
            continue;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    Ok(())
}

unsafe fn create_edit(parent: HWND, instance: HINSTANCE) -> HWND {
    let class = wide("Edit");
    let name = wide("");
    CreateWindowExW(
        0,
        class.as_ptr(),
        name.as_ptr(),
        WS_CHILD
            | WS_VISIBLE
            | WS_VSCROLL
            | WS_HSCROLL
            | ES_MULTILINE
            | ES_READONLY
            | ES_AUTOVSCROLL,
        0,
        0,
        100,
        100,
        parent,
        std::ptr::null_mut(),
        instance,
        std::ptr::null_mut(),
    )
}

unsafe fn create_status(parent: HWND, instance: HINSTANCE) -> HWND {
    let class = wide("Static");
    let name = wide("");
    CreateWindowExW(
        0,
        class.as_ptr(),
        name.as_ptr(),
        WS_CHILD | WS_VISIBLE,
        0,
        0,
        100,
        STATUS_HEIGHT,
        parent,
        std::ptr::null_mut(),
        instance,
        std::ptr::null_mut(),
    )
}

unsafe fn state_of(hwnd: HWND) -> Option<&'static mut UiState> {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if ptr == 0 {
        None
    } else {
        Some(&mut *(ptr as *mut UiState))
    }
}

/// Push the core's view model into the controls.
unsafe fn refresh(hwnd: HWND) {
    let Some(state) = state_of(hwnd) else {
        return;
    };
    let app = &mut *state.app;
    let Some(id) = app.active_tab_id() else {
        return;
    };
    // Visible text: first MAX_VIEW_BYTES of the scanned region.
    let tab = match app.tab_mut(id) {
        Ok(t) => t,
        Err(_) => return,
    };
    let scanned = tab.buffer.scanned_len();
    let text = tab
        .buffer
        .slice(0, scanned.min(MAX_VIEW_BYTES))
        .unwrap_or_default();
    let wide_text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    SendMessageW(state.edit, WM_SETTEXT, 0, wide_text.as_ptr() as LPARAM);
    let status = match app.status_line(id) {
        Ok(s) => s,
        Err(_) => return,
    };
    let line = format!(
        "{} | {} | {} | line {}, col {} | {}{}{}",
        status.title,
        status.encoding_indicator,
        status.line_ending,
        status.line,
        status.col,
        status.language,
        if status.dirty { " [modified]" } else { "" },
        if status.scan_complete {
            String::new()
        } else {
            format!(
                " [scanning {}/{}]",
                status.scanned_chars,
                status.total_chars.unwrap_or(0)
            )
        }
    );
    let wide_status = wide(&line);
    SendMessageW(state.status, WM_SETTEXT, 0, wide_status.as_ptr() as LPARAM);
}

unsafe fn layout(hwnd: HWND, state: &UiState) {
    let mut rect: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rect);
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    let edit_hwnd = state.edit;
    let status_hwnd = state.status;
    // MoveWindow via SetWindowPos is avoided; use MoveWindow from user32.
    MoveWindow(edit_hwnd, 0, 0, width, height - STATUS_HEIGHT, 1);
    MoveWindow(
        status_hwnd,
        0,
        height - STATUS_HEIGHT,
        width,
        STATUS_HEIGHT,
        1,
    );
}

#[link(name = "user32")]
extern "system" {
    fn MoveWindow(hwnd: HWND, x: i32, y: i32, width: i32, height: i32, repaint: Bool) -> Bool;
}

unsafe fn error_box(hwnd: HWND, message: &str) {
    let text = wide(message);
    let caption = wide("Notepad");
    MessageBoxW(hwnd, text.as_ptr(), caption.as_ptr(), 0x10);
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_SIZE => {
            if let Some(state) = state_of(hwnd) {
                layout(hwnd, state);
            }
            0
        }
        WM_TIMER => {
            if wparam == TIMER_ID {
                if let Some(state) = state_of(hwnd) {
                    let app = &mut *state.app;
                    if let Some(id) = app.active_tab_id() {
                        let _ = app.scan_step(id);
                        let _ = app.maybe_autosave(id);
                    }
                    refresh(hwnd);
                }
            }
            0
        }
        WM_KEYDOWN => {
            let ctrl = GetKeyState(VK_CONTROL) < 0;
            if ctrl && wparam == VK_S as usize {
                if let Some(state) = state_of(hwnd) {
                    let app = &mut *state.app;
                    if let Some(id) = app.active_tab_id() {
                        if let Err(e) = app.save_tab(id) {
                            let text = wide(&format!("Save failed: {e}"));
                            let caption = wide("Notepad");
                            MessageBoxW(hwnd, text.as_ptr(), caption.as_ptr(), 0x10);
                        }
                        refresh(hwnd);
                    }
                }
                0
            } else if ctrl && wparam == VK_TAB as usize {
                if let Some(state) = state_of(hwnd) {
                    let app = &mut *state.app;
                    app.cycle_tab();
                    refresh(hwnd);
                }
                0
            } else if ctrl && wparam == VK_G as usize {
                if let Some(state) = state_of(hwnd) {
                    let app = &mut *state.app;
                    if app.vault.is_none() {
                        if let Err(error) = app.open_default_vault() {
                            error_box(hwnd, &format!("Open vault failed: {error}"));
                            return 0;
                        }
                    }
                    if let Err(error) = graph::show(hwnd, GetModuleHandleW(std::ptr::null()), app) {
                        error_box(hwnd, &format!("Graph view failed: {error}"));
                    }
                }
                0
            } else if ctrl && wparam == VK_V as usize {
                if let Some(state) = state_of(hwnd) {
                    let app = &mut *state.app;
                    match crate::clipboard::read_clipboard_image() {
                        Ok(Some(image)) => match app.paste_image(&image) {
                            Ok(_) => refresh(hwnd),
                            Err(error) => {
                                error_box(hwnd, &format!("Image paste failed: {error}"));
                            }
                        },
                        Ok(None) => error_box(
                            hwnd,
                            "The clipboard has no PNG or DIB image. Text paste is unchanged.",
                        ),
                        Err(error) => {
                            error_box(hwnd, &format!("Clipboard image read failed: {error}"));
                        }
                    }
                }
                0
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_DROPFILES => {
            let drop = wparam as HDROP;
            let count = DragQueryFileW(drop, 0xFFFF_FFFF, std::ptr::null_mut(), 0);
            let mut files: Vec<PathBuf> = Vec::new();
            for i in 0..count {
                let len = DragQueryFileW(drop, i, std::ptr::null_mut(), 0);
                let mut buffer: Vec<u16> = vec![0; len as usize + 1];
                DragQueryFileW(drop, i, buffer.as_mut_ptr(), len + 1);
                let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
                let path = String::from_utf16_lossy(&buffer[..end]);
                files.push(PathBuf::from(path));
            }
            DragFinish(drop);
            if let Some(state) = state_of(hwnd) {
                let app = &mut *state.app;
                for file in files {
                    if let Err(e) = app.open_file(&file) {
                        let text = wide(&format!("Open failed: {e}"));
                        let caption = wide("Notepad");
                        MessageBoxW(hwnd, text.as_ptr(), caption.as_ptr(), 0x10);
                    }
                }
                refresh(hwnd);
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        WM_NCDESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
            if ptr != 0 {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr as *mut UiState));
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
