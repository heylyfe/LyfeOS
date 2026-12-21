#![allow(
    non_snake_case,
    non_camel_case_types,
    dead_code,
    clippy::upper_case_acronyms
)]

use crate::app::{parse_command, Command, Daily};
use crate::frontend::{Frontend, FrontendError};
use crate::time::system_now;
use notifications_core::windows::ToastBackend;
use std::ffi::c_void;

type Bool = i32;
type Handle = *mut c_void;
type HWND = Handle;
type HINSTANCE = Handle;
type HICON = Handle;
type HCURSOR = Handle;
type HBRUSH = Handle;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;
type COLORREF = u32;

const WM_DESTROY: u32 = 0x0002;
const WM_CLOSE: u32 = 0x0010;
const WM_SIZE: u32 = 0x0005;
const WM_SETTEXT: u32 = 0x000C;
const WM_GETTEXT: u32 = 0x000D;
const WM_GETTEXTLENGTH: u32 = 0x000E;
const WM_SETFONT: u32 = 0x0030;
const WM_COMMAND: u32 = 0x0111;
const WM_TIMER: u32 = 0x0113;
const WM_NCDESTROY: u32 = 0x0081;
const WM_CTLCOLOREDIT: u32 = 0x0133;
const WM_DRAWITEM: u32 = 0x002B;
const BS_OWNERDRAW: u32 = 0x000B;
const ODS_SELECTED: u32 = 0x0001;
const ODS_FOCUS: u32 = 0x0010;
const PS_SOLID: i32 = 0;
const NULL_BRUSH: i32 = 5;
const BK_TRANSPARENT: i32 = 1;
const DT_LEFT: u32 = 0x0000;
const DT_CENTER: u32 = 0x0001;
const DT_CALCRECT: u32 = 0x0400;
const DT_VCENTER: u32 = 0x0004;
const DT_SINGLELINE: u32 = 0x0020;
const WM_CTLCOLORSTATIC: u32 = 0x0138;
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_TABSTOP: u32 = 0x0001_0000;
const WS_BORDER: u32 = 0x0080_0000;
const WS_VSCROLL: u32 = 0x0020_0000;
const ES_MULTILINE: u32 = 0x0004;
const ES_AUTOVSCROLL: u32 = 0x0040;
const ES_AUTOHSCROLL: u32 = 0x0080;
const ES_READONLY: u32 = 0x0800;
const ES_WANTRETURN: u32 = 0x1000;
const SW_SHOW: i32 = 5;
const GWLP_USERDATA: i32 = -21;
const DEFAULT_GUI_FONT: i32 = 17;
const TIMER_ID: usize = 1;
const TIMER_MS: u32 = 1000;
const IDC_CALCULATOR: usize = 101;
const IDC_CLOCK: usize = 102;
const IDC_NOTES: usize = 103;
const IDC_RUN: usize = 104;
const IDC_COMMAND: usize = 105;
const IDC_CONTENT: usize = 106;
const IDC_OUTPUT: usize = 107;
const IDC_CALENDAR: usize = 108;
const EN_CHANGE: usize = 0x0300;
const MB_YESNOCANCEL: u32 = 0x0000_0003;
const MB_ICONERROR: u32 = 0x0000_0010;
const IDYES: i32 = 6;
const IDNO: i32 = 7;

#[repr(C)]
#[derive(Clone, Copy)]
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
    fn SetProcessDpiAwarenessContext(context: Handle) -> Bool;
    fn GetDpiForWindow(hwnd: HWND) -> u32;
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
    fn SendMessageW(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    fn SetWindowLongPtrW(hwnd: HWND, index: i32, value: isize) -> isize;
    fn GetWindowLongPtrW(hwnd: HWND, index: i32) -> isize;
    fn MessageBoxW(hwnd: HWND, text: *const u16, caption: *const u16, kind: u32) -> i32;
    fn GetStockObject(index: i32) -> Handle;
    fn MoveWindow(hwnd: HWND, x: i32, y: i32, width: i32, height: i32, repaint: Bool) -> Bool;
    fn DestroyWindow(hwnd: HWND) -> Bool;
    fn FillRect(hdc: Handle, rect: *const RECT, brush: HBRUSH) -> i32;
    fn DrawTextW(hdc: Handle, text: *const u16, count: i32, rect: *mut RECT, format: u32) -> i32;
    fn GetWindowTextW(hwnd: HWND, text: *mut u16, max: i32) -> i32;
    fn InvalidateRect(hwnd: HWND, rect: *const RECT, erase: Bool) -> Bool;
}

#[repr(C)]
struct DRAWITEMSTRUCT {
    CtlType: u32,
    CtlID: u32,
    itemID: u32,
    itemAction: u32,
    itemState: u32,
    hwndItem: HWND,
    hDC: Handle,
    rcItem: RECT,
    itemData: usize,
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateSolidBrush(color: COLORREF) -> HBRUSH;
    fn DeleteObject(object: Handle) -> Bool;
    fn SetTextColor(hdc: Handle, color: COLORREF) -> COLORREF;
    fn SetBkColor(hdc: Handle, color: COLORREF) -> COLORREF;
    fn SetBkMode(hdc: Handle, mode: i32) -> i32;
    fn CreatePen(style: i32, width: i32, color: COLORREF) -> Handle;
    fn SelectObject(hdc: Handle, object: Handle) -> Handle;
    fn RoundRect(hdc: Handle, l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> Bool;
    #[allow(clippy::too_many_arguments)]
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strikeout: u32,
        charset: u32,
        output_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face: *const u16,
    ) -> Handle;
}

struct UiState {
    app: *mut Daily<ToastBackend>,
    command: HWND,
    content: HWND,
    output: HWND,
    note_path: Option<String>,
    dirty: bool,
    setting_text: bool,
    font: Handle,
    field_brush: HBRUSH,
    /// The mode button showing the bookmark ribbon (Calculator, Clock, ...).
    active: usize,
}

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

impl Frontend<ToastBackend> for Win32Frontend {
    fn run(&mut self, app: &mut Daily<ToastBackend>) -> Result<(), FrontendError> {
        unsafe { run_window(app) }
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

fn colorref(rgb: design_tokens::Rgb) -> COLORREF {
    design_tokens::ui::colorref(rgb)
}

/// The shared LyfeOS UI font (Yu Gothic UI, body size) at `dpi`.
unsafe fn ui_font(dpi: u32) -> Handle {
    let face = wide(design_tokens::ui::fonts::UI);
    let size = design_tokens::ui::Metrics::standard().font_body;
    // 5 = CLEARTYPE_QUALITY, 1 = DEFAULT_CHARSET.
    CreateFontW(
        -design_tokens::ui::Metrics::scale(size, dpi),
        0,
        0,
        0,
        400,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        face.as_ptr(),
    )
}

unsafe fn run_window(app: &mut Daily<ToastBackend>) -> Result<(), FrontendError> {
    SetProcessDpiAwarenessContext(-4isize as Handle);
    let instance = GetModuleHandleW(std::ptr::null());
    if instance.is_null() {
        return Err(FrontendError("GetModuleHandleW failed".into()));
    }
    let theme = design_tokens::ui::UiTheme::dark();
    let background = CreateSolidBrush(colorref(theme.background));
    let class_name = wide("LyfeOSDailyWindow");
    let mut class: WNDCLASSW = std::mem::zeroed();
    class.lpfnWndProc = Some(window_proc);
    class.hInstance = instance;
    class.hbrBackground = background;
    class.lpszClassName = class_name.as_ptr();
    class.hCursor = GetStockObject(32512);
    if RegisterClassW(&class) == 0 {
        return Err(FrontendError(format!(
            "RegisterClassW failed: {}",
            GetLastError()
        )));
    }
    let title = wide("Daily — calculator, clock, sticky notes");
    let hwnd = CreateWindowExW(
        0,
        class_name.as_ptr(),
        title.as_ptr(),
        WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        0x8000_0000u32 as i32,
        0x8000_0000u32 as i32,
        1000,
        720,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        instance,
        std::ptr::null_mut(),
    );
    if hwnd.is_null() {
        return Err(FrontendError(format!(
            "CreateWindowExW failed: {}",
            GetLastError()
        )));
    }
    let state = Box::new(UiState {
        app: app as *mut Daily<ToastBackend>,
        command: create_control(
            hwnd,
            instance,
            IDC_COMMAND,
            "Edit",
            "calc 0.1+0.2",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL,
        ),
        content: create_control(
            hwnd,
            instance,
            IDC_CONTENT,
            "Edit",
            "# Sticky note\n",
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WS_BORDER
                | WS_VSCROLL
                | ES_MULTILINE
                | ES_AUTOVSCROLL
                | ES_WANTRETURN,
        ),
        output: create_control(
            hwnd,
            instance,
            IDC_OUTPUT,
            "Edit",
            "",
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WS_BORDER
                | WS_VSCROLL
                | ES_MULTILINE
                | ES_AUTOVSCROLL
                | ES_READONLY,
        ),
        note_path: None,
        dirty: false,
        setting_text: false,
        font: ui_font(GetDpiForWindow(hwnd)),
        field_brush: CreateSolidBrush(colorref(theme.surface_raised)),
        active: IDC_CALCULATOR,
    });
    let font = if state.font.is_null() {
        GetStockObject(DEFAULT_GUI_FONT)
    } else {
        state.font
    };
    for control in [state.command, state.content, state.output] {
        if control.is_null() {
            return Err(FrontendError("Daily control creation failed".into()));
        }
        SendMessageW(control, WM_SETFONT, font as WPARAM, 1);
    }
    for (id, text) in [
        (IDC_CALCULATOR, "Calculator"),
        (IDC_CLOCK, "Clock"),
        (IDC_CALENDAR, "Calendar"),
        (IDC_NOTES, "Notes"),
        (IDC_RUN, "Run"),
    ] {
        let control = create_control(
            hwnd,
            instance,
            id,
            "Button",
            text,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW,
        );
        if control.is_null() {
            return Err(FrontendError("Daily button creation failed".into()));
        }
        SendMessageW(control, WM_SETFONT, font as WPARAM, 1);
    }
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
    SetTimer(hwnd, TIMER_ID, TIMER_MS, std::ptr::null());
    if let Some(state) = state_of(hwnd) {
        set_output(state, crate::app::help_lines().join("\n"));
        tick(state);
    }
    ShowWindow(hwnd, SW_SHOW);
    UpdateWindow(hwnd);
    layout(hwnd);

    let mut message: MSG = std::mem::zeroed();
    loop {
        let result = GetMessageW(&mut message, std::ptr::null_mut(), 0, 0);
        if result == -1 {
            return Err(FrontendError(format!(
                "GetMessageW failed: {}",
                GetLastError()
            )));
        }
        if result == 0 {
            break;
        }
        TranslateMessage(&message);
        DispatchMessageW(&message);
    }
    Ok(())
}

unsafe fn create_control(
    parent: HWND,
    instance: HINSTANCE,
    id: usize,
    class: &str,
    text: &str,
    style: u32,
) -> HWND {
    let class = wide(class);
    let text = wide(text);
    CreateWindowExW(
        0,
        class.as_ptr(),
        text.as_ptr(),
        style,
        0,
        0,
        100,
        30,
        parent,
        id as Handle,
        instance,
        std::ptr::null_mut(),
    )
}

unsafe fn state_of(hwnd: HWND) -> Option<&'static mut UiState> {
    let pointer = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if pointer == 0 {
        None
    } else {
        Some(&mut *(pointer as *mut UiState))
    }
}

unsafe fn text_of(control: HWND) -> String {
    let length = SendMessageW(control, WM_GETTEXTLENGTH, 0, 0) as usize;
    let mut buffer = vec![0u16; length + 1];
    SendMessageW(
        control,
        WM_GETTEXT,
        buffer.len() as WPARAM,
        buffer.as_mut_ptr() as LPARAM,
    );
    let end = buffer
        .iter()
        .position(|character| *character == 0)
        .unwrap_or(length);
    String::from_utf16_lossy(&buffer[..end])
}

unsafe fn set_text(control: HWND, value: &str) {
    let value = wide(value);
    SendMessageW(control, WM_SETTEXT, 0, value.as_ptr() as LPARAM);
}

unsafe fn set_output(state: &mut UiState, value: String) {
    set_text(state.output, &value);
}

unsafe fn append_output(state: &mut UiState, value: &str) {
    if value.is_empty() {
        return;
    }
    let current = text_of(state.output);
    let next = if current.is_empty() {
        value.to_owned()
    } else {
        format!("{current}\n{value}")
    };
    set_output(state, next);
}

unsafe fn set_content(state: &mut UiState, value: &str) {
    state.setting_text = true;
    set_text(state.content, value);
    state.setting_text = false;
    state.dirty = false;
}

unsafe fn execute(state: &mut UiState) {
    let command_text = text_of(state.command);
    let content = text_of(state.content);
    let command = match parse_command(&command_text) {
        Ok(command) => command,
        Err(error) => {
            set_output(state, format!("Error: {error}"));
            return;
        }
    };
    let app = &mut *state.app;
    match app.execute(command.clone(), &content, system_now()) {
        Ok(response) => {
            set_output(state, response.lines.join("\n"));
            if let Some(note) = response.editor {
                state.note_path = Some(note.path);
                set_content(state, &note.markdown);
            }
            if matches!(command, Command::NoteDelete { .. }) {
                state.note_path = None;
                set_content(state, "");
            }
        }
        Err(error) => set_output(state, format!("Error: {error}")),
    }
}

unsafe fn tick(state: &mut UiState) {
    let app = &mut *state.app;
    match app.execute(Command::Tick, "", system_now()) {
        Ok(response) => append_output(state, &response.lines.join("\n")),
        Err(error) => append_output(state, &format!("Clock error: {error}")),
    }
}

unsafe fn fill(hdc: Handle, rect: &RECT, color: design_tokens::Rgb) {
    let brush = CreateSolidBrush(colorref(color));
    FillRect(hdc, rect, brush);
    DeleteObject(brush);
}

/// Paints a Daily button in the shared look: raised surface, hairline,
/// 8 px radius; Run is the one filled (primary) button; the active mode
/// carries a small rose bookmark ribbon (shiori) and accent text; keyboard
/// focus gets the 2 px focus ring.
unsafe fn draw_button(hwnd: HWND, item: &DRAWITEMSTRUCT) {
    let theme = design_tokens::ui::UiTheme::dark();
    let metrics = design_tokens::ui::Metrics::standard();
    let dpi = GetDpiForWindow(hwnd).max(96);
    let scale = |v: i32| design_tokens::ui::Metrics::scale(v, dpi);
    let hdc = item.hDC;
    let r = item.rcItem;
    let id = item.CtlID as usize;
    let pressed = item.itemState & ODS_SELECTED != 0;
    let focused = item.itemState & ODS_FOCUS != 0;
    let active = state_of(hwnd).is_some_and(|s| s.active == id);
    let primary = id == IDC_RUN;

    fill(hdc, &r, theme.background);
    let (face, text, edge) = if primary {
        (theme.accent_fill, theme.accent_text, theme.accent_fill)
    } else if active {
        (theme.surface_raised, theme.accent, theme.accent)
    } else {
        (
            if pressed {
                theme.surface
            } else {
                theme.surface_raised
            },
            theme.text,
            theme.border,
        )
    };
    let radius = scale(metrics.radius) * 2;
    let brush = CreateSolidBrush(colorref(face));
    let pen = CreatePen(PS_SOLID, 1, colorref(edge));
    let old_brush = SelectObject(hdc, brush);
    let old_pen = SelectObject(hdc, pen);
    RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_brush);
    DeleteObject(pen);
    DeleteObject(brush);

    let mut label = [0u16; 64];
    let length = GetWindowTextW(item.hwndItem, label.as_mut_ptr(), label.len() as i32);
    let mut measure = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    DrawTextW(
        hdc,
        label.as_ptr(),
        length,
        &mut measure,
        DT_SINGLELINE | DT_CALCRECT,
    );
    let mut text_rect = r;
    let mut format = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
    if active && !primary {
        // The ribbon never covers the label: shiori_layout moves the label
        // clear of it, or leaves the ribbon out when there is no room.
        let layout = design_tokens::ui::shiori_layout(
            design_tokens::ui::Rect {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
            },
            measure.right - measure.left,
            measure.bottom - measure.top,
            dpi,
        );
        if let Some(ribbon) = layout.ribbon {
            let rose = design_tokens::TokenSet::embedded()
                .palette_color("rose")
                .unwrap_or(theme.accent);
            let ribbon = RECT {
                left: ribbon.left,
                top: ribbon.top,
                right: ribbon.right,
                bottom: ribbon.bottom,
            };
            fill(hdc, &ribbon, rose);
            text_rect.left = layout.text.left;
            format = DT_LEFT | DT_VCENTER | DT_SINGLELINE;
        }
    }
    if pressed {
        text_rect.top += 1;
        text_rect.bottom += 1;
    }
    SetBkMode(hdc, BK_TRANSPARENT);
    SetTextColor(hdc, colorref(text));
    DrawTextW(hdc, label.as_ptr(), length, &mut text_rect, format);

    if focused {
        let width = scale(metrics.focus_width);
        let pen = CreatePen(PS_SOLID, width, colorref(theme.focus_ring));
        let old_pen = SelectObject(hdc, pen);
        let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
        let inset = width / 2;
        RoundRect(
            hdc,
            r.left + inset,
            r.top + inset,
            r.right - inset + 1,
            r.bottom - inset + 1,
            radius,
            radius,
        );
        SelectObject(hdc, old_brush);
        SelectObject(hdc, old_pen);
        DeleteObject(pen);
    }
}

/// Moves the bookmark ribbon to the mode button `id` and repaints the row.
unsafe fn set_active(hwnd: HWND, state: &mut UiState, id: usize) {
    state.active = id;
    for button in [IDC_CALCULATOR, IDC_CLOCK, IDC_CALENDAR, IDC_NOTES] {
        InvalidateRect(GetDlgItem(hwnd, button as i32), std::ptr::null(), 0);
    }
}

unsafe fn layout(hwnd: HWND) {
    let Some(state) = state_of(hwnd) else {
        return;
    };
    let mut rect: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rect);
    let dpi = GetDpiForWindow(hwnd).max(96);
    let scale = |value: i32| value * dpi as i32 / 96;
    let metrics = design_tokens::ui::Metrics::standard();
    let margin = scale(metrics.window_padding);
    let gap = scale(metrics.gap);
    let button_height = scale(metrics.control_height);
    let command_height = scale(metrics.control_height);
    let status_height = scale(24);
    let width = (rect.right - rect.left).max(scale(320));
    let height = (rect.bottom - rect.top).max(scale(240));
    let button_width = (width - 2 * margin - 4 * gap) / 5;
    for (index, id) in [IDC_CALCULATOR, IDC_CLOCK, IDC_CALENDAR, IDC_NOTES, IDC_RUN]
        .into_iter()
        .enumerate()
    {
        let control = GetDlgItem(hwnd, id as i32);
        MoveWindow(
            control,
            margin + index as i32 * (button_width + gap),
            margin,
            button_width,
            button_height,
            1,
        );
    }
    let command_y = margin + button_height + gap;
    MoveWindow(
        state.command,
        margin,
        command_y,
        width - 2 * margin,
        command_height,
        1,
    );
    let content_y = command_y + command_height + gap;
    let available = height - content_y - status_height - 3 * gap;
    let pane_height = (available / 2).max(scale(40));
    MoveWindow(
        state.content,
        margin,
        content_y,
        width - 2 * margin,
        pane_height,
        1,
    );
    MoveWindow(
        state.output,
        margin,
        content_y + pane_height + gap,
        width - 2 * margin,
        pane_height,
        1,
    );
}

#[link(name = "user32")]
extern "system" {
    fn GetDlgItem(hwnd: HWND, id: i32) -> HWND;
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_SIZE => {
            layout(hwnd);
            0
        }
        WM_TIMER => {
            if wparam == TIMER_ID {
                if let Some(state) = state_of(hwnd) {
                    tick(state);
                }
            }
            0
        }
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            let notification = wparam >> 16;
            if let Some(state) = state_of(hwnd) {
                match id {
                    IDC_RUN => execute(state),
                    IDC_CALCULATOR => {
                        set_active(hwnd, state, IDC_CALCULATOR);
                        set_text(state.command, "calc 0.1+0.2");
                        set_output(state, "Calculator\ncalc <expression>\nsci <expression>\nconvert <category> <value> <from> <to>".into());
                    }
                    IDC_CLOCK => {
                        set_active(hwnd, state, IDC_CLOCK);
                        set_text(state.command, "status");
                        set_output(state, "Clock\ntimer start 5m tea\nstopwatch start\nalarm add 2030-01-02T03:04 stretch\nstatus".into());
                    }
                    IDC_CALENDAR => {
                        set_active(hwnd, state, IDC_CALENDAR);
                        set_text(state.command, "calendar today");
                        set_output(state, "Calendar\ncalendar today\ncalendar week 2026-01-12\ncalendar month 2026-01\nevent add 2026-01-15T10:00 2026-01-15T11:00 UTC Planning".into());
                    }
                    IDC_NOTES => {
                        set_active(hwnd, state, IDC_NOTES);
                        set_text(state.command, "note list");
                        set_output(state, "Sticky notes\nnote new <title> uses the Markdown editor.\nnote open|save|delete <file.md>".into());
                    }
                    IDC_CONTENT if notification == EN_CHANGE => {
                        if !state.setting_text && state.note_path.is_some() {
                            state.dirty = true;
                        }
                    }
                    _ => return DefWindowProcW(hwnd, message, wparam, lparam),
                }
            }
            0
        }
        WM_CLOSE => {
            if let Some(state) = state_of(hwnd) {
                if state.dirty && state.note_path.is_some() {
                    let text = wide("Save the current sticky note before closing?");
                    let caption = wide("Daily");
                    match MessageBoxW(hwnd, text.as_ptr(), caption.as_ptr(), MB_YESNOCANCEL) {
                        IDYES => {
                            let path = state.note_path.clone().unwrap_or_default();
                            let content = text_of(state.content);
                            let app = &mut *state.app;
                            match app.execute(Command::NoteSave { path }, &content, system_now()) {
                                Ok(_) => state.dirty = false,
                                Err(error) => {
                                    set_output(state, format!("Save failed: {error}"));
                                    return 0;
                                }
                            }
                        }
                        IDNO => state.dirty = false,
                        _ => return 0,
                    }
                }
                DestroyWindow(hwnd);
            }
            0
        }
        // Inputs and the read-only output pane follow the dark theme instead
        // of drawing as white system boxes on the dark window.
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => match state_of(hwnd) {
            Some(state) if !state.field_brush.is_null() => {
                let theme = design_tokens::ui::UiTheme::dark();
                SetTextColor(wparam as Handle, colorref(theme.text));
                SetBkColor(wparam as Handle, colorref(theme.surface_raised));
                state.field_brush as LRESULT
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        },
        WM_DRAWITEM => {
            let item = &*(lparam as *const DRAWITEMSTRUCT);
            draw_button(hwnd, item);
            1
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_ID);
            PostQuitMessage(0);
            0
        }
        WM_NCDESTROY => {
            let pointer = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
            if pointer != 0 {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let state = Box::from_raw(pointer as *mut UiState);
                for object in [state.font, state.field_brush] {
                    if !object.is_null() {
                        DeleteObject(object);
                    }
                }
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
