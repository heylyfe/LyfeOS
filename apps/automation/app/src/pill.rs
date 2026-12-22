//! The small window on top of everything that says what is going on, and stops
//! it when clicked. It never takes the keyboard.

#![allow(unsafe_code)]

use crate::draw::Painter;
use design_tokens::ui::win32;
use design_tokens::ui::Metrics;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Dwm as dwm;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const CLASS: &str = "LyfeOS.Automation.Pill";
const WIDTH: i32 = 340;
const HEIGHT: i32 = 52;

pub struct Pill(HWND);

impl Pill {
    /// `stop` is the command that a click sends to `owner`.
    pub fn show(owner: HWND, stop: i32, text: &str) -> Self {
        let class = win32::wide(CLASS);
        let text = win32::wide(text);
        unsafe {
            let instance = GetModuleHandleW(null());
            // Fails when it is there already, which is fine.
            ui::RegisterClassExW(&ui::WNDCLASSEXW {
                cbSize: size_of::<ui::WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                hCursor: ui::LoadCursorW(null_mut(), ui::IDC_HAND),
                lpszClassName: class.as_ptr(),
                ..Default::default()
            });
            let dpi = GetDpiForSystem().max(96);
            let (width, height) = (Metrics::scale(WIDTH, dpi), Metrics::scale(HEIGHT, dpi));
            let left = (ui::GetSystemMetrics(ui::SM_CXSCREEN) - width) / 2;
            let hwnd = ui::CreateWindowExW(
                ui::WS_EX_TOPMOST | ui::WS_EX_TOOLWINDOW | ui::WS_EX_NOACTIVATE,
                class.as_ptr(),
                text.as_ptr(),
                ui::WS_POPUP,
                left,
                Metrics::scale(12, dpi),
                width,
                height,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, owner as isize);
            ui::SetPropW(hwnd, class.as_ptr(), stop as isize as _);
            let round = dwm::DWMWCP_ROUND;
            dwm::DwmSetWindowAttribute(
                hwnd,
                dwm::DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&raw const round).cast(),
                4,
            );
            ui::ShowWindow(hwnd, ui::SW_SHOWNOACTIVATE);
            Self(hwnd)
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.0
    }

    pub fn exists(&self) -> bool {
        !self.0.is_null()
    }

    pub fn say(&self, text: &str) {
        if win32::window_text(self.0) != text {
            win32::set_text(self.0, text);
            unsafe {
                gdi::InvalidateRect(self.0, null(), 0);
            }
        }
    }
}

impl Drop for Pill {
    fn drop(&mut self) {
        unsafe {
            ui::DestroyWindow(self.0);
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match message {
        ui::WM_MOUSEACTIVATE => ui::MA_NOACTIVATE as isize,
        ui::WM_LBUTTONUP => {
            let owner = ui::GetWindowLongPtrW(hwnd, ui::GWLP_USERDATA) as HWND;
            let stop = ui::GetPropW(hwnd, win32::wide(CLASS).as_ptr()) as usize;
            ui::PostMessageW(owner, ui::WM_COMMAND, stop, 0);
            0
        }
        ui::WM_PAINT => {
            let mut paint = gdi::PAINTSTRUCT::default();
            let hdc = gdi::BeginPaint(hwnd, &mut paint);
            let mut rect = RECT::default();
            ui::GetClientRect(hwnd, &mut rect);
            Painter::for_pill(|painter| painter.pill(hdc, rect, &win32::window_text(hwnd)));
            gdi::EndPaint(hwnd, &paint);
            0
        }
        ui::WM_NCDESTROY => {
            ui::RemovePropW(hwnd, win32::wide(CLASS).as_ptr());
            0
        }
        _ => ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
