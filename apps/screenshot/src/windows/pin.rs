use super::icon::{handle as icon_handle, small_handle as small_icon_handle};
use super::wide;
use crate::{fit_frame, initial_pin_bounds, Frame, Point, Rect};
use design_tokens::ui::win32::{fill_rect, system_theme};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicPtr, Ordering};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, StretchDIBits,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, PostMessageW, RegisterClassExW,
    SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_SHOW,
    WM_APP, WM_DESTROY, WM_PAINT, WM_SIZE, WNDCLASSEXW, WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW,
};

pub const WM_PIN_CLOSED: u32 = WM_APP + 0x55;

static ACTIVE_PINS: AtomicPtr<PinGroup> = AtomicPtr::new(null_mut());

struct PinWindow {
    hwnd: HWND,
    frame: Frame,
}

pub struct PinGroup {
    host: HWND,
    windows: Vec<PinWindow>,
}

impl Default for PinGroup {
    fn default() -> Self {
        Self {
            host: null_mut(),
            windows: Vec::new(),
        }
    }
}

impl PinGroup {
    pub fn show(&mut self, host: HWND, frame: Frame, cursor: Point) -> std::io::Result<()> {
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
        let work = Rect::new(
            info.rcWork.left,
            info.rcWork.top,
            info.rcWork.right,
            info.rcWork.bottom,
        );
        let bounds = initial_pin_bounds(frame.width(), frame.height(), cursor, work, dpi_x.max(96))
            .ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "the pinned capture has invalid dimensions",
                )
            })?;
        self.host = host;
        ACTIVE_PINS.store(self, Ordering::SeqCst);
        let hwnd = create_pin_window(bounds, dpi_x.max(96))?;
        self.windows.retain(|window| !window.hwnd.is_null());
        self.windows.push(PinWindow { hwnd, frame });
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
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
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.windows.iter().all(|window| window.hwnd.is_null())
    }

    pub fn hide(&mut self) {
        ACTIVE_PINS.store(null_mut(), Ordering::SeqCst);
        for window in self.windows.drain(..) {
            if !window.hwnd.is_null() {
                unsafe {
                    DestroyWindow(window.hwnd);
                }
            }
        }
        self.host = null_mut();
    }

    fn handle_message(
        &mut self,
        hwnd: HWND,
        message: u32,
        _wparam: WPARAM,
        _lparam: LPARAM,
    ) -> Option<LRESULT> {
        let host = self.host;
        let window = self.windows.iter_mut().find(|window| window.hwnd == hwnd)?;
        match message {
            WM_PAINT => {
                paint_window(window);
                Some(0)
            }
            WM_SIZE => {
                unsafe {
                    InvalidateRect(hwnd, null(), 1);
                }
                Some(0)
            }
            WM_DESTROY => {
                window.hwnd = null_mut();
                unsafe {
                    PostMessageW(host, WM_PIN_CLOSED, 0, 0);
                }
                Some(0)
            }
            _ => None,
        }
    }
}

impl Drop for PinGroup {
    fn drop(&mut self) {
        self.hide();
    }
}

unsafe extern "system" fn pin_wndproc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let group = ACTIVE_PINS.load(Ordering::SeqCst);
    if !group.is_null() {
        if let Some(result) = unsafe { &mut *group }.handle_message(hwnd, message, wparam, lparam) {
            return result;
        }
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

fn create_pin_window(bounds: Rect, dpi: u32) -> std::io::Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = wide("LyfeOS.Screenshot.Pin");
        let window_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(pin_wndproc),
            hInstance: instance,
            hIcon: icon_handle(),
            hIconSm: small_icon_handle(),
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        RegisterClassExW(&window_class);
        let title = wide("Screenshot — Pinned capture");
        // Room for the title bar and edges, so the picture fills the inside without bars.
        let mut outer = RECT {
            left: 0,
            top: 0,
            right: bounds.width() as i32,
            bottom: bounds.height() as i32,
        };
        AdjustWindowRectExForDpi(&mut outer, WS_OVERLAPPEDWINDOW, 0, WS_EX_TOPMOST, dpi);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            bounds.left,
            bounds.top,
            outer.right - outer.left,
            outer.bottom - outer.top,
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

fn paint_window(window: &PinWindow) {
    let mut paint = PAINTSTRUCT::default();
    let dc = unsafe { BeginPaint(window.hwnd, &mut paint) };
    if dc.is_null() {
        return;
    }
    let mut client = RECT::default();
    unsafe {
        GetClientRect(window.hwnd, &mut client);
    }
    fill_rect(dc, &client, system_theme().background);
    let area = Rect::new(client.left, client.top, client.right, client.bottom);
    if let Some(target) = fit_frame(window.frame.width(), window.frame.height(), area) {
        let mut info: BITMAPINFO = unsafe { zeroed() };
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: window.frame.width() as i32,
            biHeight: -(window.frame.height() as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..unsafe { zeroed() }
        };
        unsafe {
            StretchDIBits(
                dc,
                target.left,
                target.top,
                target.width() as i32,
                target.height() as i32,
                0,
                0,
                window.frame.width() as i32,
                window.frame.height() as i32,
                window.frame.pixels().as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
    unsafe {
        EndPaint(window.hwnd, &paint);
    }
}
