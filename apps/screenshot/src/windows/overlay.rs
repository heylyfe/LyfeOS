use super::capture::cursor_position;
use super::icon::{handle as icon_handle, small_handle as small_icon_handle};
use super::wide;
use crate::theme::ScreenshotColors;
use crate::{hex_color, DesktopFrame, Point, Rect};
use design_tokens::ui::{colorref, Metrics};
use design_tokens::Rgb;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicPtr, Ordering};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW,
    FillRect, GetDC, ReleaseDC, SelectObject, SetBkMode, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, DT_CENTER, DT_NOPREFIX,
    DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, LoadCursorW, RegisterClassExW, SendMessageW,
    SetCursor, SetWindowPos, ShowWindow, UpdateLayeredWindow, HCURSOR, HWND_TOPMOST, IDC_CROSS,
    MA_NOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_APP,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_SETCURSOR, WNDCLASSEXW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

pub const WM_SELECTION_MOUSE: u32 = WM_APP + 0x51;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureDestination {
    Image,
    Ocr,
    Vault,
    Color,
}

static ACTIVE: AtomicPtr<OverlayGroup> = AtomicPtr::new(null_mut());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseKind {
    Down,
    Move,
    Up,
}

#[derive(Clone, Copy, Debug)]
pub struct MouseEvent {
    pub kind: MouseKind,
    pub point: Point,
    pub dragging: bool,
}

struct OverlayWindow {
    hwnd: HWND,
    monitor_index: usize,
    visible: bool,
}

pub struct OverlayGroup {
    host: HWND,
    windows: Vec<OverlayWindow>,
    capturing: bool,
    destination: CaptureDestination,
}

impl Default for OverlayGroup {
    fn default() -> Self {
        Self {
            host: null_mut(),
            windows: Vec::new(),
            capturing: false,
            destination: CaptureDestination::Image,
        }
    }
}

impl OverlayGroup {
    pub fn show(
        &mut self,
        host: HWND,
        desktop: &DesktopFrame,
        destination: CaptureDestination,
    ) -> std::io::Result<()> {
        self.hide();
        self.host = host;
        self.destination = destination;
        ACTIVE.store(self, Ordering::SeqCst);
        let result = (|| {
            for (index, monitor) in desktop.monitors.iter().enumerate() {
                let hwnd = create_overlay_window(monitor.bounds)?;
                self.windows.push(OverlayWindow {
                    hwnd,
                    monitor_index: index,
                    visible: false,
                });
            }
            self.update(desktop, None, Point::default(), None);
            Ok(())
        })();
        if result.is_err() {
            self.hide();
        }
        result
    }

    pub fn update(
        &mut self,
        desktop: &DesktopFrame,
        selection: Option<Rect>,
        cursor: Point,
        color: Option<Rgb>,
    ) {
        for window in &mut self.windows {
            let Some(monitor) = desktop.monitors.get(window.monitor_index) else {
                continue;
            };
            if let Err(error) = unsafe {
                paint_window(
                    window,
                    desktop,
                    monitor.bounds,
                    selection,
                    cursor,
                    self.destination,
                    color,
                )
            } {
                eprintln!("Screenshot overlay: {error}");
            }
        }
    }

    pub fn hide(&mut self) {
        unsafe {
            ReleaseCapture();
        }
        self.capturing = false;
        for window in self.windows.drain(..) {
            unsafe {
                DestroyWindow(window.hwnd);
            }
        }
        ACTIVE.store(null_mut(), Ordering::SeqCst);
        self.host = null_mut();
    }

    fn forward(&mut self, hwnd: HWND, message: u32) {
        let Some(point) = cursor_position() else {
            return;
        };
        if !self.windows.iter().any(|window| window.hwnd == hwnd) {
            return;
        }
        let kind = match message {
            WM_LBUTTONDOWN => MouseKind::Down,
            WM_LBUTTONUP => MouseKind::Up,
            _ => MouseKind::Move,
        };
        if kind == MouseKind::Down {
            unsafe {
                SetCapture(hwnd);
            }
            self.capturing = true;
        }
        let event = MouseEvent {
            kind,
            point,
            dragging: self.capturing,
        };
        if kind == MouseKind::Up {
            unsafe {
                ReleaseCapture();
            }
            self.capturing = false;
        }
        unsafe {
            SendMessageW(
                self.host,
                WM_SELECTION_MOUSE,
                0,
                &event as *const MouseEvent as LPARAM,
            );
        }
    }
}

impl Drop for OverlayGroup {
    fn drop(&mut self) {
        self.hide();
    }
}

unsafe extern "system" fn overlay_wndproc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_SETCURSOR => {
            let cursor: HCURSOR = unsafe { LoadCursorW(null_mut(), IDC_CROSS) };
            unsafe {
                SetCursor(cursor);
            }
            1
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE => {
            let active = ACTIVE.load(Ordering::SeqCst);
            if !active.is_null() {
                unsafe { &mut *active }.forward(hwnd, message);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn create_overlay_window(bounds: Rect) -> std::io::Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = wide("LyfeOS.Screenshot.Overlay");
        let window_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(overlay_wndproc),
            hInstance: instance,
            hIcon: icon_handle(),
            hIconSm: small_icon_handle(),
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        RegisterClassExW(&window_class);
        let title = wide("Screenshot");
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            bounds.left,
            bounds.top,
            bounds.width() as i32,
            bounds.height() as i32,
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

unsafe fn paint_window(
    window: &mut OverlayWindow,
    desktop: &DesktopFrame,
    monitor: Rect,
    selection: Option<Rect>,
    cursor: Point,
    destination: CaptureDestination,
    color: Option<Rgb>,
) -> std::io::Result<()> {
    let local = Rect::new(
        monitor.left - desktop.bounds.left,
        monitor.top - desktop.bounds.top,
        monitor.right - desktop.bounds.left,
        monitor.bottom - desktop.bounds.top,
    );
    let frame = desktop
        .image
        .crop(local)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    let width = frame.width() as i32;
    let height = frame.height() as i32;
    let screen = unsafe { GetDC(null_mut()) };
    if screen.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    let memory = unsafe { CreateCompatibleDC(screen) };
    if memory.is_null() {
        unsafe { ReleaseDC(null_mut(), screen) };
        return Err(std::io::Error::last_os_error());
    }
    let mut info: BITMAPINFO = unsafe { zeroed() };
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width,
        biHeight: -height,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..unsafe { zeroed() }
    };
    let mut bits = null_mut();
    let bitmap =
        unsafe { CreateDIBSection(memory, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
    if bitmap.is_null() || bits.is_null() {
        unsafe {
            DeleteDC(memory);
            ReleaseDC(null_mut(), screen);
        }
        return Err(std::io::Error::last_os_error());
    }
    unsafe {
        std::ptr::copy_nonoverlapping(frame.pixels().as_ptr(), bits.cast::<u8>(), frame.byte_len());
    }
    let previous = unsafe { SelectObject(memory, bitmap) };
    let colors = ScreenshotColors::system();
    let (cobalt, sky, paper, _, ink) = colors.win32_rgb();
    let cobalt_brush = unsafe { CreateSolidBrush(cobalt) };
    let sky_brush = unsafe { CreateSolidBrush(sky) };
    let paper_brush = unsafe { CreateSolidBrush(paper) };
    let color_brush = color.map(|value| unsafe { CreateSolidBrush(colorref(value)) });
    unsafe {
        SetTextColor(memory, ink);
        SetBkMode(memory, TRANSPARENT as i32);
    }
    if monitor.contains(cursor) {
        let x = cursor.x - monitor.left;
        let y = cursor.y - monitor.top;
        unsafe {
            fill(memory, Rect::new(x, 0, x + 1, height), sky_brush);
            fill(memory, Rect::new(0, y, width, y + 1), sky_brush);
        }
    }
    if let Some(selection) = selection.and_then(|region| region.intersection(monitor)) {
        let local = offset_rect(selection, monitor);
        let dpi = unsafe { GetDpiForWindow(window.hwnd) }.max(96);
        let thickness = (dpi / 96).max(1) as i32;
        unsafe {
            fill(
                memory,
                Rect::new(local.left, local.top, local.right, local.top + thickness),
                cobalt_brush,
            );
            fill(
                memory,
                Rect::new(
                    local.left,
                    local.bottom - thickness,
                    local.right,
                    local.bottom,
                ),
                cobalt_brush,
            );
            fill(
                memory,
                Rect::new(local.left, local.top, local.left + thickness, local.bottom),
                cobalt_brush,
            );
            fill(
                memory,
                Rect::new(
                    local.right - thickness,
                    local.top,
                    local.right,
                    local.bottom,
                ),
                cobalt_brush,
            );
        }
        let scale = dpi as f32 / 96.0;
        let readout_width = (360.0 * scale) as i32;
        let readout_height = (52.0 * scale) as i32;
        let x = (local.left + thickness + 8).clamp(0, (width - readout_width).max(0));
        let y = (local.top - readout_height - 8).clamp(0, (height - readout_height).max(0));
        let readout = Rect::new(x, y, x + readout_width, y + readout_height);
        let instructions = match destination {
            CaptureDestination::Image => "Hold Ctrl to draw on it · Esc cancel",
            CaptureDestination::Ocr => "Copy text · hold Shift for a table · Esc cancel",
            CaptureDestination::Vault => "Notepad · release to save link · Esc cancel",
            CaptureDestination::Color => "Colour picker · click to copy · Esc cancel",
        };
        let text = wide(&format!(
            "{} × {}\n{instructions}",
            selection.width(),
            selection.height()
        ));
        let mut draw_rect = raw_rect(readout);
        unsafe {
            FillRect(memory, &draw_rect, paper_brush);
            DrawTextW(
                memory,
                text.as_ptr(),
                -1,
                &mut draw_rect,
                DT_NOPREFIX | DT_WORDBREAK,
            );
        }
    }
    if selection.is_none() && destination == CaptureDestination::Image && monitor.contains(cursor) {
        // Before the first drag, away from the middle of the screen.
        let dpi = unsafe { GetDpiForWindow(window.hwnd) }.max(96);
        let left = ((width - Metrics::scale(520, dpi)) / 2).max(0);
        let top = if cursor.y - monitor.top < Metrics::scale(80, dpi) {
            height - Metrics::scale(48, dpi)
        } else {
            Metrics::scale(16, dpi)
        };
        let mut hint = raw_rect(Rect::new(
            left,
            top,
            (left + Metrics::scale(520, dpi)).min(width),
            top + Metrics::scale(32, dpi),
        ));
        let text =
            wide("Drag a part of the screen · F this monitor · A window · D all · Esc cancel");
        unsafe {
            FillRect(memory, &hint, paper_brush);
            DrawTextW(
                memory,
                text.as_ptr(),
                -1,
                &mut hint,
                DT_NOPREFIX | DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
    }
    if destination == CaptureDestination::Color && monitor.contains(cursor) {
        let dpi = unsafe { GetDpiForWindow(window.hwnd) }.max(96);
        let readout_width = Metrics::scale(280, dpi);
        let readout_height = Metrics::scale(64, dpi);
        let offset = Metrics::scale(16, dpi);
        let x = (cursor.x - monitor.left + offset).clamp(0, (width - readout_width).max(0));
        let y = (cursor.y - monitor.top - readout_height - offset)
            .clamp(0, (height - readout_height).max(0));
        let readout = Rect::new(x, y, x + readout_width, y + readout_height);
        let swatch_size = Metrics::scale(40, dpi);
        let swatch = Rect::new(
            readout.left + Metrics::scale(8, dpi),
            readout.top + Metrics::scale(12, dpi),
            readout.left + Metrics::scale(8, dpi) + swatch_size,
            readout.top + Metrics::scale(12, dpi) + swatch_size,
        );
        let text = color.map_or_else(
            || "Move over the screen\nClick to copy · Esc cancel".to_owned(),
            |value| format!("{}\nClick to copy · Esc cancel", hex_color(value)),
        );
        let text_left = if color.is_some() {
            swatch.right + Metrics::scale(8, dpi)
        } else {
            readout.left + Metrics::scale(8, dpi)
        };
        let mut draw_rect = raw_rect(Rect::new(
            text_left,
            readout.top + Metrics::scale(8, dpi),
            readout.right - Metrics::scale(8, dpi),
            readout.bottom,
        ));
        let raw_readout = raw_rect(readout);
        let raw_swatch = raw_rect(swatch);
        let text = wide(&text);
        unsafe {
            FillRect(memory, &raw_readout, paper_brush);
            if let Some(brush) = color_brush {
                FillRect(memory, &raw_swatch, brush);
            }
            DrawTextW(
                memory,
                text.as_ptr(),
                -1,
                &mut draw_rect,
                DT_NOPREFIX | DT_WORDBREAK,
            );
        }
    }
    let pixels = unsafe { std::slice::from_raw_parts_mut(bits.cast::<u8>(), frame.byte_len()) };
    for alpha in pixels.chunks_exact_mut(4) {
        alpha[3] = 255;
    }
    let position = POINT {
        x: monitor.left,
        y: monitor.top,
    };
    let size = SIZE {
        cx: width,
        cy: height,
    };
    let source = POINT { x: 0, y: 0 };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let updated = unsafe {
        UpdateLayeredWindow(
            window.hwnd,
            screen,
            &position,
            &size,
            memory,
            &source,
            0,
            &blend,
            ULW_ALPHA,
        )
    };
    unsafe {
        SelectObject(memory, previous);
        DeleteObject(cobalt_brush);
        DeleteObject(sky_brush);
        DeleteObject(paper_brush);
        if let Some(brush) = color_brush {
            DeleteObject(brush);
        }
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(null_mut(), screen);
    }
    if updated == 0 {
        return Err(std::io::Error::last_os_error());
    }
    if !window.visible {
        unsafe {
            ShowWindow(window.hwnd, SW_SHOWNOACTIVATE);
            SetWindowPos(
                window.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
        window.visible = true;
    }
    Ok(())
}

unsafe fn fill(
    memory: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: Rect,
    brush: windows_sys::Win32::Graphics::Gdi::HBRUSH,
) {
    let raw = raw_rect(rect);
    unsafe {
        FillRect(memory, &raw, brush);
    }
}

fn offset_rect(rect: Rect, origin: Rect) -> Rect {
    Rect::new(
        rect.left - origin.left,
        rect.top - origin.top,
        rect.right - origin.left,
        rect.bottom - origin.top,
    )
}

fn raw_rect(rect: Rect) -> RECT {
    RECT {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}
