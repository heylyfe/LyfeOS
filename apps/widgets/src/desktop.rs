//! Where a widget stands among the other windows: under all of them and just
//! above the desktop icons, also after Win+D. Only `SetWindowPos` is used;
//! nothing goes inside Explorer.

use std::ptr::null_mut;
use widgets_core::Area;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

/// The window that holds the desktop icons.
fn icons() -> HWND {
    unsafe extern "system" fn look(hwnd: HWND, found: isize) -> i32 {
        let view = design_tokens::ui::win32::wide("SHELLDLL_DefView");
        let inside = ui::FindWindowExW(hwnd, null_mut(), view.as_ptr(), std::ptr::null());
        if inside.is_null() {
            return 1;
        }
        *(found as *mut HWND) = hwnd;
        0
    }
    let mut found: HWND = null_mut();
    unsafe {
        ui::EnumWindows(Some(look), &raw mut found as isize);
    }
    found
}

fn program(hwnd: HWND) -> u32 {
    let mut id = 0;
    unsafe {
        ui::GetWindowThreadProcessId(hwnd, &mut id);
    }
    id
}

/// Whether Win+D lifted the desktop above the open windows.
fn is_lifted(icons: HWND) -> bool {
    let (explorer, own) = (program(icons), std::process::id());
    let mut below = icons;
    unsafe {
        loop {
            below = ui::GetWindow(below, ui::GW_HWNDNEXT);
            if below.is_null() {
                return false;
            }
            let other = ![explorer, own].contains(&program(below));
            if other && ui::IsWindowVisible(below) != 0 && ui::IsIconic(below) == 0 {
                return true;
            }
        }
    }
}

fn is_below(hwnd: HWND, other: HWND) -> bool {
    let mut next = other;
    unsafe {
        while !next.is_null() {
            next = ui::GetWindow(next, ui::GW_HWNDNEXT);
            if next == hwnd {
                return true;
            }
        }
    }
    false
}

pub fn put_down(widgets: &[HWND]) {
    let how = ui::SWP_NOMOVE | ui::SWP_NOSIZE | ui::SWP_NOACTIVATE | ui::SWP_NOOWNERZORDER;
    let icons = icons();
    let lifted = !icons.is_null() && is_lifted(icons);
    for hwnd in widgets {
        unsafe {
            if !lifted {
                ui::SetWindowPos(*hwnd, ui::HWND_BOTTOM, 0, 0, 0, 0, how);
            }
            if !icons.is_null() && is_below(*hwnd, icons) {
                let above = ui::GetWindow(icons, ui::GW_HWNDPREV);
                ui::SetWindowPos(*hwnd, above, 0, 0, 0, 0, how);
            }
        }
    }
}

fn area(rect: RECT) -> Area {
    Area {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

fn info(monitor: gdi::HMONITOR) -> gdi::MONITORINFO {
    let mut info = gdi::MONITORINFO {
        cbSize: size_of::<gdi::MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        gdi::GetMonitorInfoW(monitor, &mut info);
    }
    info
}

/// The screen nearest to a point: its handle and its area without the taskbar.
pub fn screen_at(at: (i32, i32)) -> (gdi::HMONITOR, Area) {
    let point = POINT { x: at.0, y: at.1 };
    let monitor = unsafe { gdi::MonitorFromPoint(point, gdi::MONITOR_DEFAULTTONEAREST) };
    (monitor, area(info(monitor).rcWork))
}

/// Whether the window in front hides the whole screen that `hwnd` is on.
pub fn is_covered(hwnd: HWND) -> bool {
    unsafe {
        let front = ui::GetForegroundWindow();
        // The empty desktop is itself a window as large as the screen.
        let desktops = [icons(), ui::GetDesktopWindow()].map(program);
        let uncovers = [desktops[0], desktops[1], std::process::id()];
        if front.is_null() || uncovers.contains(&program(front)) {
            return false;
        }
        let monitor = gdi::MonitorFromWindow(hwnd, gdi::MONITOR_DEFAULTTONEAREST);
        if gdi::MonitorFromWindow(front, gdi::MONITOR_DEFAULTTONEAREST) != monitor {
            return false;
        }
        let (mut window, screen) = (RECT::default(), info(monitor).rcWork);
        ui::GetWindowRect(front, &mut window);
        window.left <= screen.left
            && window.top <= screen.top
            && window.right >= screen.right
            && window.bottom >= screen.bottom
    }
}
