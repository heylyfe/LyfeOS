use crate::{
    virtual_bounds, CaptureBackend, CaptureError, DesktopFrame, Frame, Monitor, Point, Rect,
    MAX_FRAME_BYTES,
};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
    EnumDisplayMonitors, GetDC, GetDIBits, GetMonitorInfoW, ReleaseDC, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, HDC, HMONITOR, MONITORINFO,
    MONITORINFOEXW, SRCCOPY,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetWindowRect, IsIconic, IsWindowVisible,
};

#[derive(Debug, Default)]
pub struct WindowsCapture;

impl WindowsCapture {
    pub fn new() -> Self {
        Self
    }
}

impl CaptureBackend for WindowsCapture {
    fn capture(&mut self) -> Result<DesktopFrame, CaptureError> {
        let monitors = self.monitors()?;
        let bounds = virtual_bounds(&monitors).map_err(|error| CaptureError::Failed(error.0))?;
        let active_window = active_window_rect();
        let width = i32::try_from(bounds.width())
            .map_err(|_| CaptureError::Failed("desktop width is too large".to_owned()))?;
        let height = i32::try_from(bounds.height())
            .map_err(|_| CaptureError::Failed("desktop height is too large".to_owned()))?;
        let byte_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or_else(|| CaptureError::Failed("desktop dimensions overflow".to_owned()))?;
        if byte_len > MAX_FRAME_BYTES {
            return Err(CaptureError::Failed(format!(
                "desktop needs {byte_len} bytes; the bounded limit is {MAX_FRAME_BYTES}"
            )));
        }
        let image = unsafe { capture_pixels(bounds, width, height, byte_len) }?;
        Ok(DesktopFrame {
            bounds,
            image,
            monitors,
            active_window,
        })
    }

    fn monitors(&mut self) -> Result<Vec<Monitor>, CaptureError> {
        monitor_list()
    }
}

unsafe fn capture_pixels(
    bounds: Rect,
    width: i32,
    height: i32,
    byte_len: usize,
) -> Result<Frame, CaptureError> {
    let screen = GetDC(null_mut());
    if screen.is_null() {
        return Err(last_error("GetDC"));
    }
    let memory = CreateCompatibleDC(screen);
    if memory.is_null() {
        ReleaseDC(null_mut(), screen);
        return Err(last_error("CreateCompatibleDC"));
    }
    let bitmap = CreateCompatibleBitmap(screen, width, height);
    if bitmap.is_null() {
        DeleteDC(memory);
        ReleaseDC(null_mut(), screen);
        return Err(last_error("CreateCompatibleBitmap"));
    }
    let previous = SelectObject(memory, bitmap);
    let result = (|| {
        if previous.is_null() {
            return Err(last_error("SelectObject"));
        }
        if BitBlt(
            memory,
            0,
            0,
            width,
            height,
            screen,
            bounds.left,
            bounds.top,
            SRCCOPY | CAPTUREBLT,
        ) == 0
        {
            return Err(last_error("BitBlt"));
        }
        let mut pixels = vec![0; byte_len];
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: byte_len as u32,
            ..zeroed()
        };
        if GetDIBits(
            memory,
            bitmap,
            0,
            height as u32,
            pixels.as_mut_ptr().cast(),
            &mut info,
            DIB_RGB_COLORS,
        ) == 0
        {
            return Err(last_error("GetDIBits"));
        }
        Frame::opaque_bgra(width as u32, height as u32, width as usize * 4, pixels)
            .map_err(|error| CaptureError::Failed(error.to_string()))
    })();
    SelectObject(memory, previous);
    DeleteObject(bitmap);
    DeleteDC(memory);
    ReleaseDC(null_mut(), screen);
    result
}

fn monitor_list() -> Result<Vec<Monitor>, CaptureError> {
    let mut handles = Vec::new();
    let result = unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(collect_monitor),
            &mut handles as *mut Vec<HMONITOR> as LPARAM,
        )
    };
    if result == 0 {
        return Err(last_error("EnumDisplayMonitors"));
    }
    let mut monitors = Vec::with_capacity(handles.len());
    for (index, handle) in handles.into_iter().enumerate() {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(handle, &mut info as *mut _ as *mut MONITORINFO) } == 0 {
            return Err(last_error("GetMonitorInfoW"));
        }
        let (mut dpi_x, mut dpi_y) = (96, 96);
        unsafe {
            GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        }
        if dpi_x == 0 {
            dpi_x = 96;
        }
        if dpi_y == 0 {
            dpi_y = 96;
        }
        let raw = info.monitorInfo.rcMonitor;
        monitors.push(Monitor {
            id: index,
            bounds: rect(raw),
            dpi_x,
            dpi_y,
            primary: info.monitorInfo.dwFlags & 1 != 0,
        });
    }
    if monitors.is_empty() {
        return Err(CaptureError::Failed("no active monitors".to_owned()));
    }
    Ok(monitors)
}

unsafe extern "system" fn collect_monitor(
    monitor: HMONITOR,
    _: HDC,
    _: *mut RECT,
    data: LPARAM,
) -> BOOL {
    let handles = unsafe { &mut *(data as *mut Vec<HMONITOR>) };
    handles.push(monitor);
    1
}

fn active_window_rect() -> Option<Rect> {
    let window = unsafe { GetForegroundWindow() };
    if window.is_null()
        || unsafe { IsIconic(window) } != 0
        || unsafe { IsWindowVisible(window) } == 0
    {
        return None;
    }
    let mut raw = RECT::default();
    let extended = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            &mut raw as *mut _ as *mut _,
            size_of::<RECT>() as u32,
        )
    };
    if extended < 0 && unsafe { GetWindowRect(window, &mut raw) } == 0 {
        return None;
    }
    let rect = rect(raw);
    (!rect.is_empty()).then_some(rect)
}

fn rect(raw: RECT) -> Rect {
    Rect::new(raw.left, raw.top, raw.right, raw.bottom)
}

fn last_error(operation: &str) -> CaptureError {
    CaptureError::Failed(format!("{operation}: {}", std::io::Error::last_os_error()))
}

pub fn cursor_position() -> Option<Point> {
    let mut point = POINT::default();
    (unsafe { GetCursorPos(&mut point) } != 0).then_some(Point::new(point.x, point.y))
}
