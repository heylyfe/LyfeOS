//! Thin Windows overlay: a per-user, topmost, click-through layered window at
//! the top centre of the monitor the user is working on.
//!
//! - Never takes focus: `WS_EX_NOACTIVATE`, `SW_SHOWNOACTIVATE`,
//!   `MA_NOACTIVATE`, `SWP_NOACTIVATE`.
//! - Click-through: `WS_EX_TRANSPARENT` + `HTTRANSPARENT`, except while Echo's
//!   pill shows a button: then the button takes clicks, still without focus.
//! - No taskbar or Alt+Tab entry: `WS_EX_TOOLWINDOW`.
//! - Per-monitor DPI v2 on the overlay's thread only; no admin, no hooks,
//!   no injection, no registry writes.
//! - Solid pixels painted by [`crate::paint`]; no DWM blur or acrylic.
#![allow(unsafe_code)]

use std::cell::Cell;
use std::ffi::c_void;
use std::io;
use std::mem::{size_of, zeroed};
use std::ptr::{copy_nonoverlapping, null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW, GetDC,
    GetMonitorInfoW, MonitorFromWindow, ReleaseDC, SelectObject, SetBkMode, SetTextColor,
    AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    BLENDFUNCTION, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_CENTER,
    DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FF_DONTCARE, FW_NORMAL, MONITORINFO,
    MONITOR_DEFAULTTOPRIMARY, OUT_DEFAULT_PRECIS, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetForegroundWindow,
    GetWindowLongPtrW, GetWindowRect, LoadCursorW, PeekMessageW, RegisterClassExW, SetCursor,
    SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage,
    UpdateLayeredWindow, GWL_EXSTYLE, HTCLIENT, HTTRANSPARENT, HWND_TOPMOST, IDC_HAND,
    MA_NOACTIVATE, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE,
    SW_SHOWNOACTIVATE, ULW_ALPHA, WDA_EXCLUDEFROMCAPTURE, WM_LBUTTONUP, WM_MOUSEACTIVATE,
    WM_NCHITTEST, WM_SETCURSOR, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use design_tokens::Rgb;

use crate::paint::{
    echo_button, paint, paint_echo, paint_echo_outline, Canvas, Colors, EchoRenderer, PillRenderer,
    ECHO_PILL_HEIGHT, ECHO_PILL_WIDTH, TOP_MARGIN,
};
use crate::{EchoFrame, PillFrame};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

thread_local! {
    /// The button's place in the pill's window, while there is one.
    static BUTTON: Cell<Option<[i32; 4]>> = const { Cell::new(None) };
    static PRESSED: Cell<bool> = const { Cell::new(false) };
}

/// Whether the point is on the button. Points are in the window's own pixels.
fn on_button(x: i32, y: i32) -> bool {
    BUTTON.get().is_some_and(|[left, top, right, bottom]| {
        (left..right).contains(&x) && (top..bottom).contains(&y)
    })
}

fn point(lparam: LPARAM) -> (i32, i32) {
    (lparam as i16 as i32, (lparam >> 16) as i16 as i32)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_NCHITTEST => {
            let (x, y) = point(lparam);
            let mut window = RECT::default();
            // SAFETY: our own window and a local out-param.
            unsafe { GetWindowRect(hwnd, &mut window) };
            if on_button(x - window.left, y - window.top) {
                HTCLIENT as LRESULT
            } else {
                HTTRANSPARENT as LRESULT
            }
        }
        WM_LBUTTONUP => {
            let (x, y) = point(lparam);
            if on_button(x, y) {
                PRESSED.set(true);
            }
            0
        }
        WM_SETCURSOR => {
            // SAFETY: a shared system cursor, never freed.
            unsafe { SetCursor(LoadCursorW(null_mut(), IDC_HAND)) };
            1
        }
        // SAFETY: forwarding the arguments Windows gave us.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Target {
    work_left: i32,
    work_right: i32,
    work_top: i32,
    monitor_left: i32,
    monitor_top: i32,
    monitor_right: i32,
    monitor_bottom: i32,
    scale: f32,
}

/// The overlay window. Create and drive it from one thread with a message
/// loop (call [`Overlay::pump`] between frames).
pub struct Overlay {
    hwnd: HWND,
    outline_hwnd: HWND,
    colors: Colors,
    visible: bool,
    outline_visible: bool,
    last_target: Option<Target>,
}

impl Overlay {
    pub fn new() -> io::Result<Self> {
        // SAFETY: plain Win32 calls with owned, NUL-terminated buffers that
        // outlive the calls; the class is registered once per process (a
        // second registration fails harmlessly and CreateWindow still works).
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let instance = GetModuleHandleW(null());
            let class = wide("LyfeOS.JarvisPill");
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                ..zeroed()
            };
            RegisterClassExW(&wc);
            let hwnd = create_window(instance, &class, &wide("JARVIS"))?;
            Ok(Self {
                hwnd,
                outline_hwnd: null_mut(),
                colors: Colors::from_tokens(),
                visible: false,
                outline_visible: false,
                last_target: None,
            })
        }
    }

    /// Dispatch pending window messages without blocking.
    pub fn pump(&self) {
        // SAFETY: standard non-blocking message loop on this thread.
        unsafe {
            let mut msg: MSG = zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    fn pump_echo(&mut self) -> io::Result<bool> {
        Overlay::pump(self);
        let target = self.target();
        let changed = self.last_target != Some(target);
        self.last_target = Some(target);
        Ok(changed)
    }

    fn target(&self) -> Target {
        // SAFETY: out-params are locals sized as the API requires.
        unsafe {
            let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
            let mut info: MONITORINFO = zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(monitor, &mut info);
            let (mut dx, mut dy) = (96u32, 96u32);
            if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) != 0 {
                dx = 96;
            }
            Target {
                work_left: info.rcWork.left,
                work_right: info.rcWork.right,
                work_top: info.rcWork.top,
                monitor_left: info.rcMonitor.left,
                monitor_top: info.rcMonitor.top,
                monitor_right: info.rcMonitor.right,
                monitor_bottom: info.rcMonitor.bottom,
                scale: dx as f32 / 96.0,
            }
        }
    }

    fn ensure_outline_window(&mut self) -> io::Result<HWND> {
        if self.outline_hwnd.is_null() {
            // SAFETY: the class was registered by `new` on this thread.
            unsafe {
                self.outline_hwnd = create_window(
                    GetModuleHandleW(null()),
                    &wide("LyfeOS.JarvisPill"),
                    &wide("Echo acting outline"),
                )?;
            }
        }
        Ok(self.outline_hwnd)
    }

    /// Lets the mouse reach the pill's button, or nothing at all.
    fn set_button(&mut self, button: Option<[i32; 4]>) {
        if BUTTON.replace(button).is_some() == button.is_some() {
            return;
        }
        PRESSED.set(false);
        // SAFETY: our own window handle.
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let through = WS_EX_TRANSPARENT as isize;
            let style = match button {
                Some(_) => style & !through,
                None => style | through,
            };
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, style);
        }
    }

    fn hide_all(&mut self) {
        self.set_button(None);
        hide_window(self.hwnd, &mut self.visible);
        hide_window(self.outline_hwnd, &mut self.outline_visible);
    }
}

fn create_window(instance: *mut c_void, class: &[u16], title: &[u16]) -> io::Result<HWND> {
    // SAFETY: all strings are NUL-terminated and outlive the call.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            instance,
            null(),
        )
    };
    if hwnd.is_null() {
        Err(io::Error::last_os_error())
    } else {
        // The pill stays out of the pictures an AI model looks at. Windows
        // older than 10 version 2004 refuses this, and the pill is then in them.
        // SAFETY: our own window handle.
        unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) };
        Ok(hwnd)
    }
}

fn show_window(hwnd: HWND, visible: &mut bool) {
    if hwnd.is_null() || *visible {
        return;
    }
    // SAFETY: our own window handle, shown without activation.
    unsafe {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
        );
    }
    *visible = true;
}

fn hide_window(hwnd: HWND, visible: &mut bool) {
    if hwnd.is_null() || !*visible {
        return;
    }
    // SAFETY: our own window handle.
    unsafe { ShowWindow(hwnd, SW_HIDE) };
    *visible = false;
}

fn update_layered(
    hwnd: HWND,
    canvas: &Canvas,
    x: i32,
    y: i32,
    echo: Option<(&EchoFrame, f32, &Colors)>,
) -> io::Result<()> {
    let (w, h) = (canvas.width as i32, canvas.height as i32);
    if w <= 0 || h <= 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "layered canvas is empty",
        ));
    }
    // SAFETY: the DIB is w*h*4 bytes, exactly the canvas length; every GDI
    // object made here is released before returning.
    unsafe {
        let screen = GetDC(null_mut());
        let mem = CreateCompatibleDC(screen);
        let mut bmi: BITMAPINFO = zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..zeroed()
        };
        let mut bits: *mut c_void = null_mut();
        let bitmap = CreateDIBSection(mem, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let result = (|| -> io::Result<()> {
            if bitmap.is_null() || bits.is_null() {
                return Err(io::Error::last_os_error());
            }
            copy_nonoverlapping(canvas.pixels.as_ptr(), bits as *mut u8, canvas.pixels.len());
            let old = SelectObject(mem, bitmap);
            let draw_result = match echo {
                Some((frame, scale, colors)) => draw_echo_text(mem, frame, scale, colors, canvas)
                    .map(|()| finish_echo_pixels(bits as *mut u8, canvas, frame.opacity)),
                None => Ok(()),
            };
            let update_result = if draw_result.is_ok() {
                let pos = POINT { x, y };
                let size = SIZE { cx: w, cy: h };
                let src = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                if UpdateLayeredWindow(hwnd, screen, &pos, &size, mem, &src, 0, &blend, ULW_ALPHA)
                    == 0
                {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(())
                }
            } else {
                Ok(())
            };
            SelectObject(mem, old);
            DeleteObject(bitmap);
            draw_result?;
            update_result
        })();
        DeleteDC(mem);
        ReleaseDC(null_mut(), screen);
        result
    }
}

fn finish_echo_pixels(bits: *mut u8, canvas: &Canvas, opacity: f32) {
    let opacity = opacity.clamp(0.0, 1.0);
    unsafe {
        let pixels = std::slice::from_raw_parts_mut(bits, canvas.pixels.len());
        for (pixel, source) in pixels
            .chunks_exact_mut(4)
            .zip(canvas.pixels.chunks_exact(4))
        {
            if source[3] == 0 {
                pixel.fill(0);
                continue;
            }
            pixel[3] = source[3];
            for channel in pixel {
                *channel = (*channel as f32 * opacity).round() as u8;
            }
        }
    }
}

unsafe fn draw_echo_text(
    mem: *mut c_void,
    frame: &EchoFrame,
    scale: f32,
    colors: &Colors,
    canvas: &Canvas,
) -> io::Result<()> {
    let pill_width = ECHO_PILL_WIDTH * scale;
    let left = (canvas.width as f32 - pill_width) / 2.0;
    let top = TOP_MARGIN * scale;
    let text_left = left + 40.0 * scale;
    let button = echo_button(scale);
    let text_right = match frame.state.button() {
        Some(_) => button[0] as f32 - 8.0 * scale,
        None => left + pill_width - 12.0 * scale,
    };
    let label_bottom = if frame.detail.is_some() {
        31.0
    } else {
        ECHO_PILL_HEIGHT - 3.0
    };
    let mut label = RECT {
        left: text_left as i32,
        top: (top + 3.0 * scale) as i32,
        right: text_right as i32,
        bottom: (top + label_bottom * scale) as i32,
    };
    draw_text_line(mem, frame.label, &mut label, 14.0, scale, colors.glyph)?;
    if let Some(words) = frame.state.button() {
        let [left, top, right, bottom] = button;
        let mut rect = RECT {
            left,
            top,
            right,
            bottom,
        };
        draw_text_line(mem, words, &mut rect, 14.0, scale, colors.surface)?;
    }
    if let Some(detail) = frame.detail {
        let mut rect = RECT {
            left: text_left as i32,
            top: (top + 31.0 * scale) as i32,
            right: text_right as i32,
            bottom: (top + (ECHO_PILL_HEIGHT - 3.0) * scale) as i32,
        };
        draw_text_line(mem, detail, &mut rect, 11.0, scale, colors.glyph)?;
    }
    Ok(())
}

unsafe fn draw_text_line(
    mem: *mut c_void,
    text: &str,
    rect: &mut RECT,
    height: f32,
    scale: f32,
    color: Rgb,
) -> io::Result<()> {
    let face = wide("Segoe UI");
    let font = CreateFontW(
        -((height * scale).round() as i32),
        0,
        0,
        0,
        FW_NORMAL as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        OUT_DEFAULT_PRECIS as u32,
        CLIP_DEFAULT_PRECIS as u32,
        ANTIALIASED_QUALITY as u32,
        (DEFAULT_PITCH | FF_DONTCARE) as u32,
        face.as_ptr(),
    );
    if font.is_null() {
        return Err(io::Error::last_os_error());
    }
    let old = SelectObject(mem, font);
    let units = wide(text);
    SetBkMode(mem, TRANSPARENT as i32);
    SetTextColor(
        mem,
        u32::from(color.r) | (u32::from(color.g) << 8) | (u32::from(color.b) << 16),
    );
    let written = DrawTextW(
        mem,
        units.as_ptr(),
        units.len() as i32 - 1,
        rect,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
    );
    SelectObject(mem, old);
    DeleteObject(font);
    if written == 0 {
        Err(io::Error::other("DrawTextW failed"))
    } else {
        Ok(())
    }
}

impl PillRenderer for Overlay {
    type Error = io::Error;

    fn show(&mut self, frame: &PillFrame) -> io::Result<()> {
        let target = self.target();
        self.last_target = Some(target);
        let canvas = paint(frame, target.scale, &self.colors);
        let w = canvas.width as i32;
        let x = target.work_left + ((target.work_right - target.work_left) - w) / 2;
        update_layered(self.hwnd, &canvas, x, target.work_top, None)?;
        show_window(self.hwnd, &mut self.visible);
        Ok(())
    }

    fn hide(&mut self) -> io::Result<()> {
        self.hide_all();
        Ok(())
    }
}

impl EchoRenderer for Overlay {
    type Error = io::Error;

    fn show(&mut self, frame: &EchoFrame) -> io::Result<()> {
        let target = self.target();
        self.last_target = Some(target);
        if frame.show_pill && frame.opacity > 0.0 {
            let opaque = EchoFrame {
                opacity: 1.0,
                ..*frame
            };
            let canvas = paint_echo(&opaque, target.scale, &self.colors);
            let w = canvas.width as i32;
            let x = target.work_left + ((target.work_right - target.work_left) - w) / 2;
            update_layered(
                self.hwnd,
                &canvas,
                x,
                target.work_top,
                Some((frame, target.scale, &self.colors)),
            )?;
            self.set_button(frame.state.button().map(|_| echo_button(target.scale)));
            show_window(self.hwnd, &mut self.visible);
        } else {
            self.set_button(None);
            hide_window(self.hwnd, &mut self.visible);
        }
        if frame.outline.is_some_and(|outline| outline.opacity > 0.0) {
            let hwnd = self.ensure_outline_window()?;
            let width = target.monitor_right - target.monitor_left;
            let height = target.monitor_bottom - target.monitor_top;
            let canvas = paint_echo_outline(
                frame,
                width.max(0) as u32,
                height.max(0) as u32,
                &self.colors,
            );
            update_layered(hwnd, &canvas, target.monitor_left, target.monitor_top, None)?;
            show_window(hwnd, &mut self.outline_visible);
        } else {
            hide_window(self.outline_hwnd, &mut self.outline_visible);
        }
        Ok(())
    }

    fn hide(&mut self) -> io::Result<()> {
        self.hide_all();
        Ok(())
    }

    fn pump(&mut self) -> io::Result<bool> {
        self.pump_echo()
    }

    fn pressed(&mut self) -> bool {
        PRESSED.replace(false)
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        // SAFETY: our own window handles, destroyed once.
        unsafe {
            if !self.outline_hwnd.is_null() {
                DestroyWindow(self.outline_hwnd);
            }
            DestroyWindow(self.hwnd);
        }
    }
}
