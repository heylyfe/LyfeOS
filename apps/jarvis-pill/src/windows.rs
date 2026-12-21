//! Thin Windows overlay: a per-user, topmost, click-through layered window at
//! the top centre of the monitor the user is working on.
//!
//! - Never takes focus: `WS_EX_NOACTIVATE`, `SW_SHOWNOACTIVATE`,
//!   `MA_NOACTIVATE`, `SWP_NOACTIVATE`.
//! - Click-through: `WS_EX_TRANSPARENT` + `HTTRANSPARENT`.
//! - No taskbar or Alt+Tab entry: `WS_EX_TOOLWINDOW`.
//! - Per-monitor DPI v2 on the overlay's thread only; no admin, no hooks,
//!   no injection, no registry writes.
//! - Solid pixels painted by [`crate::paint`]; no DWM blur or acrylic.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::io;
use std::mem::{size_of, zeroed};
use std::ptr::{copy_nonoverlapping, null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, GetMonitorInfoW,
    MonitorFromWindow, ReleaseDC, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetForegroundWindow,
    PeekMessageW, RegisterClassExW, SetWindowPos, ShowWindow, TranslateMessage,
    UpdateLayeredWindow, HTTRANSPARENT, HWND_TOPMOST, MA_NOACTIVATE, MSG, PM_REMOVE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA,
    WM_MOUSEACTIVATE, WM_NCHITTEST, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::paint::{paint, Colors, PillRenderer};
use crate::PillFrame;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        // SAFETY: forwarding the arguments Windows gave us.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// The overlay window. Create and drive it from one thread with a message
/// loop (call [`Overlay::pump`] between frames).
pub struct Overlay {
    hwnd: HWND,
    colors: Colors,
    visible: bool,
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
            let title = wide("JARVIS");
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW,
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
            );
            if hwnd.is_null() {
                return Err(io::Error::last_os_error());
            }
            Ok(Self {
                hwnd,
                colors: Colors::from_tokens(),
                visible: false,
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

    /// Work area and DPI scale of the monitor holding the foreground window.
    fn target(&self) -> (i32, i32, i32, f32) {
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
            let w = info.rcWork;
            (w.left, w.right, w.top, dx as f32 / 96.0)
        }
    }
}

impl PillRenderer for Overlay {
    type Error = io::Error;

    fn show(&mut self, frame: &PillFrame) -> io::Result<()> {
        let (left, right, top, scale) = self.target();
        let canvas = paint(frame, scale, &self.colors);
        let (w, h) = (canvas.width as i32, canvas.height as i32);
        // SAFETY: the DIB is w*h*4 bytes, exactly the canvas length; every
        // GDI object made here is released before returning.
        unsafe {
            let screen = GetDC(null_mut());
            let mem = CreateCompatibleDC(screen);
            let mut bmi: BITMAPINFO = zeroed();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..zeroed()
            };
            let mut bits: *mut c_void = null_mut();
            let bitmap = CreateDIBSection(mem, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let result = if bitmap.is_null() || bits.is_null() {
                Err(io::Error::last_os_error())
            } else {
                copy_nonoverlapping(canvas.pixels.as_ptr(), bits as *mut u8, canvas.pixels.len());
                let old = SelectObject(mem, bitmap);
                let pos = POINT {
                    x: left + ((right - left) - w) / 2,
                    y: top,
                };
                let size = SIZE { cx: w, cy: h };
                let src = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let ok = UpdateLayeredWindow(
                    self.hwnd, screen, &pos, &size, mem, &src, 0, &blend, ULW_ALPHA,
                );
                SelectObject(mem, old);
                DeleteObject(bitmap);
                if ok == 0 {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(())
                }
            };
            DeleteDC(mem);
            ReleaseDC(null_mut(), screen);
            result?;
            if !self.visible {
                ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                );
                self.visible = true;
            }
        }
        Ok(())
    }

    fn hide(&mut self) -> io::Result<()> {
        if self.visible {
            // SAFETY: our own window handle.
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
            self.visible = false;
        }
        Ok(())
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        // SAFETY: our own window handle, destroyed once.
        unsafe { DestroyWindow(self.hwnd) };
    }
}
