use super::capture::cursor_position;
use super::icon::{handle as icon_handle, small_handle as small_icon_handle};
use super::wide;
use crate::theme::ScreenshotColors;
use crate::{Annotation, AnnotationDocument, AnnotationError, Point, Rect, MAX_PEN_POINTS};
use design_tokens::ui::Metrics;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicPtr, Ordering};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect, GetMonitorInfoW,
    InvalidateRect, MonitorFromPoint, SetBkMode, SetTextColor, StretchDIBits, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
    SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_CONTROL, VK_ESCAPE,
    VK_RETURN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetWindowTextLengthW, GetWindowTextW, PostMessageW, PostQuitMessage, RegisterClassExW,
    SendMessageW, SetForegroundWindow, ShowWindow, TranslateMessage, ES_AUTOHSCROLL, SW_SHOW,
    WM_APP, WM_COMMAND, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_PAINT, WNDCLASSEXW, WS_CHILD, WS_EX_CLIENTEDGE, WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE,
};

pub const WM_ANNOTATION_COMMIT: u32 = WM_APP + 0x52;
pub const WM_ANNOTATION_CANCEL: u32 = WM_APP + 0x53;
pub const WM_ANNOTATION_PIN: u32 = WM_APP + 0x54;

const ID_STEP_TOOL: usize = 100;
const ID_PIN_CAPTURE: usize = 101;

static ACTIVE_EDITOR: AtomicPtr<AnnotationEditor> = AtomicPtr::new(null_mut());
static ACTIVE_INPUT: AtomicPtr<TextInput> = AtomicPtr::new(null_mut());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    Arrow,
    Outline,
    Pen,
    Text,
    Step,
    Blur,
    Redact,
}

impl Tool {
    fn label(self) -> &'static str {
        match self {
            Self::Arrow => "Arrow",
            Self::Outline => "Box",
            Self::Pen => "Pen",
            Self::Text => "Text",
            Self::Step => "Step",
            Self::Blur => "Blur out",
            Self::Redact => "Redact",
        }
    }
}

#[derive(Clone, Debug)]
struct Drag {
    start: Point,
    current: Point,
    pen_points: Vec<Point>,
}

pub struct AnnotationEditor {
    host: HWND,
    hwnd: HWND,
    document: AnnotationDocument,
    tool: Tool,
    drag: Option<Drag>,
    scale: f32,
    toolbar_height: i32,
    toolbar_width: i32,
    display_width: i32,
    display_height: i32,
    status: String,
    closing: bool,
}

impl AnnotationEditor {
    pub fn show(host: HWND, mut document: AnnotationDocument) -> std::io::Result<Box<Self>> {
        document.set_colors(ScreenshotColors::system());
        let cursor = cursor_position().unwrap_or_default();
        let monitor = unsafe {
            MonitorFromPoint(
                POINT {
                    x: cursor.x,
                    y: cursor.y,
                },
                MONITOR_DEFAULTTONEAREST,
            )
        };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let (mut dpi_x, mut dpi_y) = (96, 96);
        unsafe {
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        }
        let dpi = dpi_x.max(96);
        let toolbar_height = Metrics::scale(84, dpi);
        let work = info.rcWork;
        let available_width = (work.right - work.left) * 9 / 10;
        let available_height = (work.bottom - work.top) * 3 / 4 - toolbar_height;
        let image_width = document.frame().width() as i32;
        let image_height = document.frame().height() as i32;
        let scale = (available_width as f32 / image_width as f32)
            .min(available_height as f32 / image_height as f32)
            .clamp(0.05, 1.0);
        let display_width = ((image_width as f32 * scale).round() as i32).max(1);
        let display_height = ((image_height as f32 * scale).round() as i32).max(1);
        // The help and buttons need room above a small capture too.
        let toolbar_width = display_width.max(Metrics::scale(560, dpi).min(available_width));
        let mut editor = Box::new(Self {
            host,
            hwnd: null_mut(),
            document,
            tool: Tool::Outline,
            drag: None,
            scale,
            toolbar_height,
            toolbar_width,
            display_width,
            display_height,
            status: "Drag to annotate".to_owned(),
            closing: false,
        });
        let mut desired = RECT {
            left: 0,
            top: 0,
            right: toolbar_width,
            bottom: display_height + toolbar_height,
        };
        if unsafe { AdjustWindowRectExForDpi(&mut desired, WS_OVERLAPPEDWINDOW, 0, 0, dpi) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let width = desired.right - desired.left;
        let height = desired.bottom - desired.top;
        let x = work.left + (work.right - work.left - width) / 2;
        let y = work.top + (work.bottom - work.top - height) / 2;
        editor.hwnd = create_editor_window(x, y, width, height)?;
        create_editor_buttons(editor.hwnd, toolbar_width, dpi)?;
        ACTIVE_EDITOR.store(&mut *editor, Ordering::SeqCst);
        unsafe {
            ShowWindow(editor.hwnd, SW_SHOW);
            SetForegroundWindow(editor.hwnd);
        }
        Ok(editor)
    }

    pub fn document(&self) -> &AnnotationDocument {
        &self.document
    }

    fn handle_message(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match message {
            WM_COMMAND => match wparam & 0xffff {
                ID_STEP_TOOL => {
                    self.set_tool(Tool::Step);
                    unsafe {
                        SetFocus(self.hwnd);
                    }
                    Some(0)
                }
                ID_PIN_CAPTURE => {
                    self.status = "Pin requested".to_owned();
                    self.repaint();
                    self.notify_host(WM_ANNOTATION_PIN, false);
                    unsafe {
                        SetFocus(self.hwnd);
                    }
                    Some(0)
                }
                _ => None,
            },
            WM_KEYDOWN => {
                match wparam as u32 {
                    key if key == VK_ESCAPE as u32 => self.notify_host(WM_ANNOTATION_CANCEL, false),
                    key if key == VK_RETURN as u32 => self.notify_host(WM_ANNOTATION_COMMIT, false),
                    key if key == u32::from(b'S')
                        && unsafe { GetKeyState(i32::from(VK_CONTROL)) } < 0 =>
                    {
                        self.notify_host(WM_ANNOTATION_COMMIT, true);
                    }
                    key if key == u32::from(b'A') => self.set_tool(Tool::Arrow),
                    key if key == u32::from(b'B') => self.set_tool(Tool::Outline),
                    key if key == u32::from(b'P') => self.set_tool(Tool::Pen),
                    key if key == u32::from(b'T') => self.set_tool(Tool::Text),
                    key if key == u32::from(b'N') => self.set_tool(Tool::Step),
                    key if key == u32::from(b'L') => self.set_tool(Tool::Blur),
                    key if key == u32::from(b'R') => self.set_tool(Tool::Redact),
                    key if key == u32::from(b'Z')
                        && unsafe { GetKeyState(i32::from(VK_CONTROL)) } < 0 =>
                    {
                        if self.document.undo() {
                            self.status = "Undid last annotation".to_owned();
                        }
                        self.repaint();
                    }
                    _ => return None,
                }
                Some(0)
            }
            WM_LBUTTONDOWN if !self.on_image(lparam) => Some(0),
            WM_LBUTTONDOWN => {
                let point = self.image_point(lparam);
                if self.tool == Tool::Text {
                    if let Some(text) = prompt_text(self.hwnd) {
                        self.add(Annotation::Text { at: point, text });
                    }
                } else if self.tool == Tool::Step {
                    self.add(Annotation::Step(point));
                } else {
                    self.drag = Some(Drag {
                        start: point,
                        current: point,
                        pen_points: vec![point],
                    });
                    unsafe {
                        SetCapture(self.hwnd);
                    }
                }
                Some(0)
            }
            WM_MOUSEMOVE => {
                let point = self.image_point(lparam);
                if let Some(drag) = self.drag.as_mut() {
                    drag.current = point;
                    if self.tool == Tool::Pen
                        && drag.pen_points.last() != Some(&point)
                        && drag.pen_points.len() < MAX_PEN_POINTS
                    {
                        drag.pen_points.push(point);
                    }
                    self.repaint();
                }
                Some(0)
            }
            WM_LBUTTONUP => {
                if let Some(drag) = self.drag.take() {
                    unsafe {
                        ReleaseCapture();
                    }
                    let pen_truncated = self.tool == Tool::Pen
                        && drag.pen_points.len() == MAX_PEN_POINTS
                        && drag.pen_points.last() != Some(&drag.current);
                    let annotation = self.annotation_for_drag(drag);
                    if pen_truncated {
                        self.status = AnnotationError::InvalidPen.to_string();
                    } else if let Some(annotation) = annotation {
                        self.add(annotation);
                    }
                    self.repaint();
                }
                Some(0)
            }
            WM_PAINT => {
                self.paint();
                Some(0)
            }
            WM_DESTROY => {
                if !self.closing {
                    self.notify_host(WM_ANNOTATION_CANCEL, false);
                }
                Some(0)
            }
            _ => None,
        }
    }

    fn set_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.status = format!("{} tool", tool.label());
        self.repaint();
    }

    fn add(&mut self, annotation: Annotation) {
        match self.document.add(annotation) {
            Ok(()) if self.tool == Tool::Step => {
                self.status = format!("Step {} added", self.document.step_count());
            }
            Ok(()) => self.status = format!("{} added", self.tool.label()),
            Err(error) => self.status = error.to_string(),
        }
        self.repaint();
    }

    fn annotation_for_drag(&self, drag: Drag) -> Option<Annotation> {
        let rect = Rect::from_points(drag.start, drag.current);
        match self.tool {
            Tool::Arrow if drag.start != drag.current => Some(Annotation::Arrow {
                start: drag.start,
                end: drag.current,
            }),
            Tool::Outline => Some(Annotation::Outline(rect)),
            Tool::Pen => {
                let mut points = drag.pen_points;
                if points.last() != Some(&drag.current) && points.len() < MAX_PEN_POINTS {
                    points.push(drag.current);
                }
                (points.len() >= 2 && points.last() == Some(&drag.current))
                    .then_some(Annotation::Pen(points))
            }
            Tool::Blur => Some(Annotation::Blur(rect)),
            Tool::Redact => Some(Annotation::Redact(rect)),
            _ => None,
        }
    }

    fn on_image(&self, lparam: LPARAM) -> bool {
        let x = i32::from(lparam as u16 as i16);
        let y = i32::from((lparam >> 16) as u16 as i16) - self.toolbar_height;
        (0..self.display_width).contains(&x) && (0..self.display_height).contains(&y)
    }

    fn image_point(&self, lparam: LPARAM) -> Point {
        let packed = lparam as u32;
        let x = (packed as u16) as i16 as i32;
        let y = ((packed >> 16) as u16) as i16 as i32 - self.toolbar_height;
        Point::new(
            (x as f32 / self.scale)
                .round()
                .clamp(0.0, (self.document.frame().width() - 1) as f32) as i32,
            (y as f32 / self.scale)
                .round()
                .clamp(0.0, (self.document.frame().height() - 1) as f32) as i32,
        )
    }

    fn repaint(&self) {
        unsafe {
            InvalidateRect(self.hwnd, null(), 1);
        }
    }

    fn notify_host(&self, message: u32, save: bool) {
        unsafe {
            PostMessageW(self.host, message, usize::from(save), 0);
        }
    }

    fn paint(&self) {
        let mut paint = PAINTSTRUCT::default();
        let dc = unsafe { BeginPaint(self.hwnd, &mut paint) };
        if dc.is_null() {
            return;
        }
        let colors = ScreenshotColors::system();
        let (_, _, paper, _, ink) = colors.win32_rgb();
        let brush = unsafe { CreateSolidBrush(paper) };
        let mut client = RECT::default();
        unsafe {
            GetClientRect(self.hwnd, &mut client);
            FillRect(dc, &client, brush);
            SetTextColor(dc, ink);
            SetBkMode(dc, TRANSPARENT as i32);
        }
        let instructions = wide(&format!(
            "{} · B box · A arrow · P pen · T text · N step · L blur · R redact · Ctrl+Z undo\n{} · Enter copy · Ctrl+S copy and save · Esc cancel",
            self.tool.label(),
            self.status
        ));
        let mut toolbar = RECT {
            left: 8,
            top: 4,
            right: self.toolbar_width - 8,
            bottom: self.toolbar_height / 2,
        };
        unsafe {
            DrawTextW(
                dc,
                instructions.as_ptr(),
                -1,
                &mut toolbar,
                DT_NOPREFIX | DT_WORDBREAK,
            );
        }
        let mut document = self.document.clone();
        if let Some(drag) = self.drag.clone() {
            if let Some(annotation) = self.annotation_for_drag(drag) {
                let _ = document.add(annotation);
            }
        }
        if let Ok(frame) = document.render() {
            let mut info: BITMAPINFO = unsafe { zeroed() };
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: frame.width() as i32,
                biHeight: -(frame.height() as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..unsafe { zeroed() }
            };
            unsafe {
                StretchDIBits(
                    dc,
                    0,
                    self.toolbar_height,
                    self.display_width,
                    self.display_height,
                    0,
                    0,
                    frame.width() as i32,
                    frame.height() as i32,
                    frame.pixels().as_ptr().cast(),
                    &info,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
            }
        }
        unsafe {
            DeleteObject(brush);
            EndPaint(self.hwnd, &paint);
        }
    }
}

impl Drop for AnnotationEditor {
    fn drop(&mut self) {
        self.closing = true;
        if ACTIVE_EDITOR.load(Ordering::SeqCst) == self {
            ACTIVE_EDITOR.store(null_mut(), Ordering::SeqCst);
        }
        if !self.hwnd.is_null() {
            unsafe {
                DestroyWindow(self.hwnd);
            }
        }
    }
}

unsafe extern "system" fn editor_wndproc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let editor = ACTIVE_EDITOR.load(Ordering::SeqCst);
    if !editor.is_null() {
        if let Some(result) = unsafe { &mut *editor }.handle_message(message, wparam, lparam) {
            return result;
        }
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

fn create_editor_window(x: i32, y: i32, width: i32, height: i32) -> std::io::Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = wide("LyfeOS.Screenshot.Annotation");
        let window_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(editor_wndproc),
            hInstance: instance,
            hIcon: icon_handle(),
            hIconSm: small_icon_handle(),
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        RegisterClassExW(&window_class);
        let title = wide("Screenshot — Annotate");
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            x,
            y,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(hwnd)
        }
    }
}

fn create_editor_buttons(hwnd: HWND, display_width: i32, dpi: u32) -> std::io::Result<()> {
    let metrics = Metrics::standard();
    let height = Metrics::scale(metrics.control_height, dpi);
    let y = Metrics::scale(46, dpi);
    let instance = unsafe { GetModuleHandleW(null()) };
    let create = |id: usize, x: i32, width: i32, text: &str| -> std::io::Result<()> {
        let label = wide(text);
        let button = unsafe {
            CreateWindowExW(
                0,
                wide("BUTTON").as_ptr(),
                label.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                x,
                y,
                width,
                height,
                hwnd,
                id as *mut _,
                instance,
                null(),
            )
        };
        if button.is_null() {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(())
        }
    };
    create(
        ID_STEP_TOOL,
        Metrics::scale(8, dpi),
        Metrics::scale(100, dpi),
        "Step (N)",
    )?;
    create(
        ID_PIN_CAPTURE,
        display_width - Metrics::scale(88, dpi),
        Metrics::scale(80, dpi),
        "Pin",
    )
}

struct TextInput {
    hwnd: HWND,
    edit: HWND,
    done: bool,
    result: Option<String>,
}

impl TextInput {
    fn handle_message(&mut self, message: u32, wparam: WPARAM) -> Option<LRESULT> {
        match message {
            WM_COMMAND => match wparam & 0xffff {
                1 => {
                    let length = unsafe { GetWindowTextLengthW(self.edit) };
                    if length > 0 {
                        let mut buffer = vec![0_u16; length as usize + 1];
                        let written = unsafe {
                            GetWindowTextW(self.edit, buffer.as_mut_ptr(), buffer.len() as i32)
                        };
                        self.result =
                            Some(String::from_utf16_lossy(&buffer[..written.max(0) as usize]));
                        unsafe {
                            DestroyWindow(self.hwnd);
                        }
                    }
                    Some(0)
                }
                2 => {
                    unsafe {
                        DestroyWindow(self.hwnd);
                    }
                    Some(0)
                }
                _ => None,
            },
            WM_DESTROY => {
                self.done = true;
                self.hwnd = null_mut();
                Some(0)
            }
            _ => None,
        }
    }
}

impl Drop for TextInput {
    fn drop(&mut self) {
        if ACTIVE_INPUT.load(Ordering::SeqCst) == self {
            ACTIVE_INPUT.store(null_mut(), Ordering::SeqCst);
        }
        if !self.hwnd.is_null() {
            unsafe {
                DestroyWindow(self.hwnd);
            }
        }
    }
}

unsafe extern "system" fn input_wndproc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let input = ACTIVE_INPUT.load(Ordering::SeqCst);
    if !input.is_null() {
        if let Some(result) = unsafe { &mut *input }.handle_message(message, wparam) {
            return result;
        }
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

fn prompt_text(owner: HWND) -> Option<String> {
    let mut input = Box::new(TextInput {
        hwnd: null_mut(),
        edit: null_mut(),
        done: false,
        result: None,
    });
    unsafe {
        EnableWindow(owner, 0);
    }
    let result = (|| -> std::io::Result<()> {
        let cursor = cursor_position().unwrap_or_default();
        input.hwnd = create_input_window(owner, cursor.x + 24, cursor.y + 24, &mut input.edit)?;
        ACTIVE_INPUT.store(&mut *input, Ordering::SeqCst);
        unsafe {
            ShowWindow(input.hwnd, SW_SHOW);
            SetForegroundWindow(input.hwnd);
            SetFocus(input.edit);
            let mut message = MSG::default();
            loop {
                if input.done {
                    break;
                }
                let result = GetMessageW(&mut message, null_mut(), 0, 0);
                if result == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                if result == 0 {
                    PostQuitMessage(message.wParam as i32);
                    break;
                }
                if message.message == WM_KEYDOWN {
                    let command = match message.wParam as u16 {
                        VK_RETURN => 1,
                        VK_ESCAPE => 2,
                        _ => 0,
                    };
                    if command != 0 {
                        SendMessageW(input.hwnd, WM_COMMAND, command, 0);
                        continue;
                    }
                }
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        Ok(())
    })();
    ACTIVE_INPUT.store(null_mut(), Ordering::SeqCst);
    unsafe {
        EnableWindow(owner, 1);
        SetForegroundWindow(owner);
    }
    if let Err(error) = result {
        eprintln!("Screenshot text input: {error}");
    }
    input.result.clone()
}

fn create_input_window(owner: HWND, x: i32, y: i32, edit: &mut HWND) -> std::io::Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = wide("LyfeOS.Screenshot.TextInput");
        let window_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(input_wndproc),
            hInstance: instance,
            hIcon: icon_handle(),
            hIconSm: small_icon_handle(),
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        RegisterClassExW(&window_class);
        let title = wide("Annotation text");
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            x,
            y,
            440,
            180,
            owner,
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let children = (|| -> std::io::Result<()> {
            let label = wide("Text (Enter to add, Esc to cancel)");
            if CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                label.as_ptr(),
                WS_CHILD | WS_VISIBLE,
                12,
                12,
                400,
                24,
                hwnd,
                null_mut(),
                instance,
                null(),
            )
            .is_null()
            {
                return Err(std::io::Error::last_os_error());
            }
            *edit = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                wide("EDIT").as_ptr(),
                null(),
                WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
                12,
                40,
                400,
                32,
                hwnd,
                null_mut(),
                instance,
                null(),
            );
            if (*edit).is_null() {
                return Err(std::io::Error::last_os_error());
            }
            for (id, x, text) in [(1, 244, "OK"), (2, 332, "Cancel")] {
                if CreateWindowExW(
                    0,
                    wide("BUTTON").as_ptr(),
                    wide(text).as_ptr(),
                    WS_CHILD | WS_VISIBLE,
                    x,
                    88,
                    80,
                    32,
                    hwnd,
                    id as usize as *mut _,
                    instance,
                    null(),
                )
                .is_null()
                {
                    return Err(std::io::Error::last_os_error());
                }
            }
            Ok(())
        })();
        if let Err(error) = children {
            DestroyWindow(hwnd);
            return Err(error);
        }
        Ok(hwnd)
    }
}

use windows_sys::Win32::Graphics::Gdi::{DT_NOPREFIX, DT_WORDBREAK};
use windows_sys::Win32::UI::WindowsAndMessaging::MSG;
