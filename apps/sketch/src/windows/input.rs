use crate::Point;
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows_sys::Win32::UI::Input::Pointer::{
    GetPointerInfo, GetPointerInfoHistory, GetPointerPenInfo, GetPointerPenInfoHistory,
    POINTER_INFO, POINTER_PEN_INFO,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    PEN_FLAG_ERASER, PEN_FLAG_INVERTED, PEN_MASK_PRESSURE, PT_PEN,
};

#[derive(Clone, Copy, Debug)]
pub(super) struct PointerEvent {
    pub client: Point,
    pub pressure: f32,
    pub tilt: f32,
    pub eraser: bool,
    pub time: u32,
    pub button: i32,
}

pub(super) fn pointer_events(hwnd: *mut core::ffi::c_void, wparam: usize) -> Vec<PointerEvent> {
    let identifier = (wparam & 0xffff) as u32;
    unsafe {
        let mut pen = POINTER_PEN_INFO::default();
        if GetPointerPenInfo(identifier, &mut pen) != 0 && pen.pointerInfo.pointerType == PT_PEN {
            let mut output = Vec::new();
            let history = pen.pointerInfo.historyCount;
            if history > 0 {
                let mut entries = history.saturating_add(1);
                let mut frames = vec![POINTER_PEN_INFO::default(); entries as usize];
                if GetPointerPenInfoHistory(identifier, &mut entries, frames.as_mut_ptr()) != 0 {
                    frames.truncate(entries as usize);
                    output.extend(frames.into_iter().map(|frame| pen_event(hwnd, &frame)));
                }
            }
            output.push(pen_event(hwnd, &pen));
            return output;
        }
        let mut info = POINTER_INFO::default();
        if GetPointerInfo(identifier, &mut info) == 0 {
            return Vec::new();
        }
        let mut output = Vec::new();
        if info.historyCount > 0 {
            let mut entries = info.historyCount.saturating_add(1);
            let mut frames = vec![POINTER_INFO::default(); entries as usize];
            if GetPointerInfoHistory(identifier, &mut entries, frames.as_mut_ptr()) != 0 {
                frames.truncate(entries as usize);
                output.extend(frames.into_iter().map(|frame| mouse_event(hwnd, &frame)));
            }
        }
        output.push(mouse_event(hwnd, &info));
        output
    }
}

unsafe fn pen_event(hwnd: *mut core::ffi::c_void, info: &POINTER_PEN_INFO) -> PointerEvent {
    let pressure = if info.penMask & PEN_MASK_PRESSURE != 0 {
        (info.pressure as f32 / 1024.0).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let tilt = ((info.tiltX as f64).hypot(info.tiltY as f64) / 90.0).clamp(0.0, 1.0) as f32;
    PointerEvent {
        client: client_point(hwnd, info.pointerInfo.ptPixelLocation),
        pressure,
        tilt,
        eraser: info.penFlags & (PEN_FLAG_ERASER | PEN_FLAG_INVERTED) != 0,
        time: info.pointerInfo.dwTime,
        button: info.pointerInfo.ButtonChangeType,
    }
}

unsafe fn mouse_event(hwnd: *mut core::ffi::c_void, info: &POINTER_INFO) -> PointerEvent {
    PointerEvent {
        client: client_point(hwnd, info.ptPixelLocation),
        pressure: 1.0,
        tilt: 0.0,
        eraser: false,
        time: info.dwTime,
        button: info.ButtonChangeType,
    }
}

unsafe fn client_point(hwnd: *mut core::ffi::c_void, mut point: POINT) -> Point {
    ScreenToClient(hwnd, &mut point);
    Point::new(f64::from(point.x), f64::from(point.y))
}

pub(super) fn control_down() -> bool {
    unsafe { GetKeyState(VK_CONTROL as i32) < 0 }
}

pub(super) fn shift_down() -> bool {
    unsafe { GetKeyState(VK_SHIFT as i32) < 0 }
}

pub(super) fn alt_down() -> bool {
    unsafe { GetKeyState(VK_MENU as i32) < 0 }
}

pub(super) fn wheel_delta(wparam: usize) -> i32 {
    ((wparam >> 16) as u16 as i16) as i32
}
