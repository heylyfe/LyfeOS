#![allow(unsafe_code)]

use std::mem::{size_of, zeroed};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect, GetMonitorInfoW,
    GetSysColor, InvalidateRect, MonitorFromWindow, SetBkMode, SetTextColor, COLOR_HIGHLIGHT,
    COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, DT_CENTER, DT_END_ELLIPSIS, DT_NOPREFIX,
    DT_SINGLELINE, DT_VCENTER, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTOPRIMARY, PAINTSTRUCT,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetForegroundWindow,
    GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, RegisterClassExW, SetWindowLongPtrW,
    SetWindowPos, SetWindowTextW, ShowWindow, GWLP_USERDATA, HTTRANSPARENT, HWND_TOPMOST,
    MA_NOACTIVATE, SWP_NOACTIVATE, SW_HIDE, SW_SHOWNOACTIVATE, WM_MOUSEACTIVATE, WM_NCHITTEST,
    WM_PAINT, WNDCLASSEXW, WS_BORDER, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

pub struct Overlay {
    hwnd: HWND,
    visible: bool,
}

impl Overlay {
    pub fn new() -> Result<Self, String> {
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let module = GetModuleHandleW(PCWSTR::null()).map_err(|error| error.to_string())?;
            let instance = HINSTANCE(module.0);
            let class = HSTRING::from("LyfeOS.Dictation.Status");
            let window_class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc),
                hInstance: instance,
                lpszClassName: PCWSTR(class.as_ptr()),
                ..zeroed()
            };
            if RegisterClassExW(&window_class) == 0 {
                let error = std::io::Error::last_os_error();
                if error.raw_os_error() != Some(1410) {
                    return Err(format!(
                        "cannot register the Dictation status window: {error}"
                    ));
                }
            }
            let title = HSTRING::from("Dictation");
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT,
                &class,
                &title,
                WS_POPUP | WS_BORDER,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance),
                None,
            )
            .map_err(|error| format!("cannot create the Dictation status window: {error}"))?;
            Ok(Self {
                hwnd,
                visible: false,
            })
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn show(&mut self, text: &str, mic_on: bool) -> Result<(), String> {
        unsafe {
            let text = HSTRING::from(text);
            SetWindowTextW(self.hwnd, &text).map_err(|error| error.to_string())?;
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, isize::from(mic_on));
            let scale = GetDpiForWindow(self.hwnd).max(96) as f32 / 96.0;
            let width = (560.0 * scale).round() as i32;
            let height = (48.0 * scale).round() as i32;
            let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..zeroed()
            };
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let x = info.rcWork.left + (info.rcWork.right - info.rcWork.left - width) / 2;
            let y = info.rcWork.top + (8.0 * scale).round() as i32;
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE,
            )
            .map_err(|error| error.to_string())?;
            if !self.visible {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                self.visible = true;
            }
            let _ = InvalidateRect(Some(self.hwnd), None, true);
        }
        Ok(())
    }

    pub fn hide(&mut self) {
        if self.visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn wndproc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_PAINT => {
            unsafe {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut paint);
                let mic_on = GetWindowLongPtrW(hwnd, GWLP_USERDATA) != 0;
                let background = if mic_on {
                    COLOR_HIGHLIGHT
                } else {
                    COLOR_WINDOW
                };
                let foreground = if mic_on {
                    COLOR_HIGHLIGHTTEXT
                } else {
                    COLOR_WINDOWTEXT
                };
                let brush = CreateSolidBrush(COLORREF(GetSysColor(background)));
                let mut rect = RECT::default();
                let _ = GetClientRect(hwnd, &mut rect);
                FillRect(dc, &rect, brush);
                let _ = DeleteObject(HGDIOBJ(brush.0));
                SetBkMode(dc, TRANSPARENT);
                SetTextColor(dc, COLORREF(GetSysColor(foreground)));
                let length = GetWindowTextLengthW(hwnd).max(0) as usize;
                let mut text = vec![0_u16; length + 1];
                let written = GetWindowTextW(hwnd, &mut text).max(0) as usize;
                DrawTextW(
                    dc,
                    &mut text[..written],
                    &mut rect,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
                );
                let _ = EndPaint(hwnd, &paint);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}
