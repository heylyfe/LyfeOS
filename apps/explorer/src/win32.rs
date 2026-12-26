//! Minimal Win32/GDI/shell bindings for the Explorer prototype.
//!
//! Hand-written FFI: zero external crates, which keeps the build inside the
//! project's storage budget and makes the dependency surface auditable.
#![allow(non_snake_case, non_camel_case_types, dead_code)]

use std::ffi::c_void;

pub type HWND = isize;
pub type HDC = isize;
pub type HBRUSH = isize;
pub type HFONT = isize;
pub type HINSTANCE = isize;
pub type HMENU = isize;
pub type LPARAM = isize;
pub type WPARAM = usize;
pub type LRESULT = isize;

pub const WM_DESTROY: u32 = 0x0002;
pub const WM_SIZE: u32 = 0x0005;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_LBUTTONDBLCLK: u32 = 0x0203;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_DROPFILES: u32 = 0x0233;
pub const WM_CTLCOLOREDIT: u32 = 0x0133;
pub const WM_GETMINMAXINFO: u32 = 0x0024;
pub const WM_DPICHANGED: u32 = 0x02E0;
pub const WM_APP: u32 = 0x8000;
pub const WM_APP_ASYNC: u32 = WM_APP + 2;

pub const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
pub const WS_CHILD: u32 = 0x4000_0000;
pub const WS_VISIBLE: u32 = 0x1000_0000;
pub const WS_BORDER: u32 = 0x0080_0000;
pub const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
pub const ES_AUTOHSCROLL: u32 = 0x0080;
pub const EN_CHANGE: u32 = 0x0300;
pub const EM_SETSEL: u32 = 0x00B1;
pub const EM_SETCUEBANNER: u32 = 0x1501;
pub const WM_SETFONT: u32 = 0x0030;

pub const CW_USEDEFAULT: i32 = 0x8000_0000u32 as i32;
pub const SW_SHOW: i32 = 5;
pub const SW_MINIMIZE: i32 = 6;
pub const SW_RESTORE: i32 = 9;
pub const CS_HREDRAW: u32 = 0x0002;
pub const CS_VREDRAW: u32 = 0x0001;
pub const CS_DBLCLKS: u32 = 0x0008;
pub const IDC_ARROW: u32 = 32512;

pub const DT_LEFT: u32 = 0x0000;
pub const DT_TOP: u32 = 0x0000;
pub const DT_CENTER: u32 = 0x0001;
pub const DT_RIGHT: u32 = 0x0002;
pub const DT_VCENTER: u32 = 0x0004;
pub const DT_SINGLELINE: u32 = 0x0020;
pub const DT_END_ELLIPSIS: u32 = 0x8000;
pub const DT_NOPREFIX: u32 = 0x0800;
pub const DT_WORDBREAK: u32 = 0x0010;
pub const DT_CALCRECT: u32 = 0x0400;
pub const TRANSPARENT: i32 = 1;

pub const FW_NORMAL: i32 = 400;
pub const FW_SEMIBOLD: i32 = 600;
pub const FW_BOLD: i32 = 700;
pub const DEFAULT_CHARSET: u32 = 1;
pub const CLEARTYPE_QUALITY: u32 = 5;

pub const VK_BACK: usize = 0x08;
pub const VK_TAB: usize = 0x09;
pub const VK_RETURN: usize = 0x0D;
pub const VK_SHIFT: usize = 0x10;
pub const VK_CONTROL: usize = 0x11;
pub const VK_ESCAPE: usize = 0x1B;
pub const VK_LEFT: usize = 0x25;
pub const VK_UP: usize = 0x26;
pub const VK_RIGHT: usize = 0x27;
pub const VK_DOWN: usize = 0x28;
pub const VK_DELETE: usize = 0x2E;
pub const VK_F2: usize = 0x71;
pub const VK_F3: usize = 0x72;
pub const VK_F4: usize = 0x73;
pub const VK_F5: usize = 0x74;
pub const VK_F6: usize = 0x75;
pub const VK_F7: usize = 0x76;

pub const MB_OK: u32 = 0;
pub const MB_YESNO: u32 = 0x0004;
pub const MB_ICONERROR: u32 = 0x0010;
pub const MB_ICONWARNING: u32 = 0x0030;
pub const MB_ICONQUESTION: u32 = 0x0020;
pub const MB_DEFBUTTON2: u32 = 0x0100;
pub const IDYES: i32 = 6;

pub const SRCCOPY: u32 = 0x00CC_0020;
pub const EDIT_ID: i32 = 100;
pub const FILTER_ID: i32 = 101;

pub const FO_MOVE: u32 = 1;
pub const FO_COPY: u32 = 2;
pub const FO_DELETE: u32 = 3;
pub const FOF_SILENT: u16 = 0x0004;
pub const FOF_RENAMEONCOLLISION: u16 = 0x0008;
pub const FOF_NOCONFIRMATION: u16 = 0x0010;
pub const FOF_ALLOWUNDO: u16 = 0x0040;
pub const FOF_NOERRORUI: u16 = 0x0400;
pub const FOF_WANTNUKEWARNING: u16 = 0x4000;
pub const COINIT_APARTMENTTHREADED: u32 = 0x2;
pub const MF_STRING: u32 = 0x0000;
pub const MF_SEPARATOR: u32 = 0x0800;
pub const MF_GRAYED: u32 = 0x0001;
pub const TPM_RETURNCMD: u32 = 0x0100;
pub const TPM_LEFTALIGN: u32 = 0x0000;
pub const TPM_TOPALIGN: u32 = 0x0000;
pub const SW_SHOWNORMAL: i32 = 1;
pub const SWP_NOZORDER: u32 = 0x0004;
pub const SWP_NOACTIVATE: u32 = 0x0010;
pub const PS_SOLID: i32 = 0;
pub const NULL_BRUSH: i32 = 5;
pub const WHITE_BRUSH: i32 = 0;
pub const BLACK_BRUSH: i32 = 4;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RECT {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> RECT {
        RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        }
    }
    pub fn w(&self) -> i32 {
        self.right - self.left
    }
    pub fn h(&self) -> i32 {
        self.bottom - self.top
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
    pub fn inset(&self, d: i32) -> RECT {
        RECT {
            left: self.left + d,
            top: self.top + d,
            right: self.right - d,
            bottom: self.bottom - d,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: u32,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: u32,
    pub pt: POINT,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PAINTSTRUCT {
    pub hdc: HDC,
    pub fErase: i32,
    pub rcPaint: RECT,
    pub fRestore: i32,
    pub fIncUpdate: i32,
    pub rgbReserved: [u8; 32],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FileTime {
    pub low: u32,
    pub high: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SystemTime {
    pub year: u16,
    pub month: u16,
    pub day_of_week: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub milliseconds: u16,
}

impl FileTime {
    pub fn value(&self) -> i64 {
        ((self.high as i64) << 32) | self.low as i64
    }
}

#[repr(C)]
pub struct WNDCLASSW {
    pub style: u32,
    pub lpfnWndProc: Option<WndProc>,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: isize,
    pub hCursor: isize,
    pub hbrBackground: isize,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
}

pub type WndProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct BITMAPINFOHEADER {
    pub biSize: u32,
    pub biWidth: i32,
    pub biHeight: i32,
    pub biPlanes: u16,
    pub biBitCount: u16,
    pub biCompression: u32,
    pub biSizeImage: u32,
    pub biXPelsPerMeter: i32,
    pub biYPelsPerMeter: i32,
    pub biClrUsed: u32,
    pub biClrImportant: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct BITMAPINFO {
    pub bmiHeader: BITMAPINFOHEADER,
    pub bmiColors: [u32; 3],
}

#[repr(C)]
pub struct ShFileOpStructW {
    pub hwnd: HWND,
    pub wFunc: u32,
    pub pFrom: *const u16,
    pub pTo: *const u16,
    pub fFlags: u16,
    pub fAnyOperationsAborted: i32,
    pub hNameMappings: *mut c_void,
    pub lpszProgressTitle: *const u16,
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ar = (a & 0xFF) as f32;
    let ag = ((a >> 8) & 0xFF) as f32;
    let ab = ((a >> 16) & 0xFF) as f32;
    let br = (b & 0xFF) as f32;
    let bg = ((b >> 8) & 0xFF) as f32;
    let bb = ((b >> 16) & 0xFF) as f32;
    rgb(
        (ar + (br - ar) * t) as u8,
        (ag + (bg - ag) * t) as u8,
        (ab + (bb - ab) * t) as u8,
    )
}

#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassW(class: *const WNDCLASSW) -> u16;
    pub fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: HWND,
        menu: HMENU,
        instance: HINSTANCE,
        param: *mut c_void,
    ) -> HWND;
    pub fn DefWindowProcW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    pub fn ShowWindow(hwnd: HWND, cmd: i32) -> i32;
    pub fn UpdateWindow(hwnd: HWND);
    pub fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32;
    pub fn TranslateMessage(msg: *const MSG) -> i32;
    pub fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    pub fn PostQuitMessage(code: i32);
    pub fn BeginPaint(hwnd: HWND, ps: *mut PAINTSTRUCT) -> HDC;
    pub fn EndPaint(hwnd: HWND, ps: *const PAINTSTRUCT) -> i32;
    pub fn GetClientRect(hwnd: HWND, r: *mut RECT) -> i32;
    pub fn InvalidateRect(hwnd: HWND, r: *const RECT, erase: i32) -> i32;
    pub fn FillRect(hdc: HDC, r: *const RECT, brush: HBRUSH) -> i32;
    pub fn FrameRect(hdc: HDC, r: *const RECT, brush: HBRUSH) -> i32;
    pub fn DrawTextW(hdc: HDC, text: *const u16, len: i32, r: *mut RECT, format: u32) -> i32;
    pub fn SetTimer(hwnd: HWND, id: usize, ms: u32, proc: *const c_void) -> usize;
    pub fn KillTimer(hwnd: HWND, id: usize) -> i32;
    pub fn PostMessageW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> i32;
    pub fn SendMessageW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    pub fn MoveWindow(hwnd: HWND, x: i32, y: i32, w: i32, h: i32, repaint: i32) -> i32;
    pub fn GetWindowTextW(hwnd: HWND, buf: *mut u16, max: i32) -> i32;
    pub fn SetWindowTextW(hwnd: HWND, text: *const u16) -> i32;
    pub fn SetFocus(hwnd: HWND) -> HWND;
    pub fn LoadCursorW(instance: HINSTANCE, name: *const u16) -> isize;
    pub fn MessageBoxW(hwnd: HWND, text: *const u16, caption: *const u16, flags: u32) -> i32;
    pub fn SetProcessDpiAwarenessContext(ctx: isize) -> i32;
    pub fn SetProcessDPIAware() -> i32;
    pub fn GetDC(hwnd: HWND) -> HDC;
    pub fn ReleaseDC(hwnd: HWND, hdc: HDC) -> i32;
    pub fn ScreenToClient(hwnd: HWND, pt: *mut POINT) -> i32;
    pub fn GetKeyState(key: i32) -> i16;
    pub fn DragAcceptFiles(hwnd: HWND, accept: i32);
    pub fn DragQueryFileW(hdrop: isize, index: u32, buf: *mut u16, len: u32) -> u32;
    pub fn DragQueryPoint(hdrop: isize, pt: *mut POINT) -> i32;
    pub fn DragFinish(hdrop: isize);
    pub fn GlobalAlloc(flags: u32, bytes: usize) -> isize;
    pub fn GlobalLock(handle: isize) -> *mut c_void;
    pub fn GlobalUnlock(handle: isize) -> i32;
    pub fn GetCursorPos(pt: *mut POINT) -> i32;
    pub fn SetForegroundWindow(hwnd: HWND) -> i32;
    pub fn CreatePopupMenu() -> HMENU;
    pub fn AppendMenuW(menu: HMENU, flags: u32, id: usize, item: *const u16) -> i32;
    pub fn TrackPopupMenu(
        menu: HMENU,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        hwnd: HWND,
        rect: *const RECT,
    ) -> i32;
    pub fn DestroyMenu(menu: HMENU) -> i32;
    pub fn ShellExecuteW(
        hwnd: HWND,
        op: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
    pub fn GetDpiForWindow(hwnd: HWND) -> u32;
    pub fn SetWindowPos(hwnd: HWND, after: HWND, x: i32, y: i32, w: i32, h: i32, flags: u32)
        -> i32;
    pub fn GetSystemTimeAsFileTime(ft: *mut FileTime);
    pub fn FileTimeToLocalFileTime(ft: *const FileTime, local: *mut FileTime) -> i32;
    pub fn FileTimeToSystemTime(ft: *const FileTime, st: *mut SystemTime) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(hdc: HDC) -> HDC;
    pub fn CreateCompatibleBitmap(hdc: HDC, w: i32, h: i32) -> isize;
    pub fn SelectObject(hdc: HDC, obj: isize) -> isize;
    pub fn DeleteObject(obj: isize) -> i32;
    pub fn DeleteDC(hdc: HDC) -> i32;
    pub fn BitBlt(
        dst: HDC,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        src: HDC,
        sx: i32,
        sy: i32,
        rop: u32,
    ) -> i32;
    pub fn CreateSolidBrush(color: u32) -> HBRUSH;
    pub fn CreatePen(style: i32, width: i32, color: u32) -> isize;
    pub fn MoveToEx(hdc: HDC, x: i32, y: i32, old: *mut POINT) -> i32;
    pub fn LineTo(hdc: HDC, x: i32, y: i32) -> i32;
    pub fn Polygon(hdc: HDC, points: *const POINT, count: i32) -> i32;
    pub fn Rectangle(hdc: HDC, left: i32, top: i32, right: i32, bottom: i32) -> i32;
    pub fn Ellipse(hdc: HDC, left: i32, top: i32, right: i32, bottom: i32) -> i32;
    pub fn GetStockObject(index: i32) -> isize;
    pub fn CreateDIBSection(
        hdc: HDC,
        bmi: *const BITMAPINFO,
        usage: u32,
        bits: *mut *mut c_void,
        section: isize,
        offset: u32,
    ) -> isize;
    pub fn SetTextColor(hdc: HDC, color: u32) -> u32;
    pub fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    pub fn SetBkColor(hdc: HDC, color: u32) -> u32;
    pub fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> HFONT;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
    pub fn CreateDirectoryW(path: *const u16, security: *mut c_void) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    pub fn SHFileOperationW(op: *const ShFileOpStructW) -> i32;
}

#[link(name = "ole32")]
extern "system" {
    pub fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> i32;
    pub fn CoUninitialize();
    pub fn OleInitialize(reserved: *mut c_void) -> i32;
}

// UI Automation provider interfaces, in COM ABI order.
pub const WM_GETOBJECT: u32 = 0x003D;
pub const UIA_ROOT_OBJECT_ID: i32 = -25;
pub const UIA_BOUNDING_RECTANGLE_PROPERTY_ID: i32 = 30001;
pub const UIA_CONTROL_TYPE_PROPERTY_ID: i32 = 30003;
pub const UIA_NAME_PROPERTY_ID: i32 = 30005;
pub const UIA_IS_OFFSCREEN_PROPERTY_ID: i32 = 30022;
pub const UIA_LIST_ITEM_CONTROL_TYPE_ID: i32 = 50007;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct UiaRect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

// VARIANT's record arm holds two pointers, even for scalar properties.
#[repr(C)]
#[derive(Default)]
pub struct UiaVariant {
    pub vt: u16,
    pub reserved: [u16; 3],
    pub data: [usize; 2],
}

pub type UiaPtr = *mut c_void;
#[repr(C)]
pub struct UiaUnknownVtbl {
    pub QueryInterface: unsafe extern "system" fn(UiaPtr, *const [u8; 16], *mut UiaPtr) -> i32,
    pub AddRef: unsafe extern "system" fn(UiaPtr) -> u32,
    pub Release: unsafe extern "system" fn(UiaPtr) -> u32,
}

#[repr(C)]
pub struct IRawElementProviderSimpleVtbl {
    pub unknown: UiaUnknownVtbl,
    pub get_ProviderOptions: unsafe extern "system" fn(UiaPtr, *mut i32) -> i32,
    pub GetPatternProvider: unsafe extern "system" fn(UiaPtr, i32, *mut UiaPtr) -> i32,
    pub GetPropertyValue: unsafe extern "system" fn(UiaPtr, i32, *mut UiaVariant) -> i32,
    pub get_HostRawElementProvider: unsafe extern "system" fn(UiaPtr, *mut UiaPtr) -> i32,
}

#[repr(C)]
pub struct IRawElementProviderFragmentVtbl {
    pub unknown: UiaUnknownVtbl,
    pub Navigate: unsafe extern "system" fn(UiaPtr, i32, *mut UiaPtr) -> i32,
    pub GetRuntimeId: unsafe extern "system" fn(UiaPtr, *mut UiaPtr) -> i32,
    pub get_BoundingRectangle: unsafe extern "system" fn(UiaPtr, *mut UiaRect) -> i32,
    pub GetEmbeddedFragmentRoots: unsafe extern "system" fn(UiaPtr, *mut UiaPtr) -> i32,
    pub SetFocus: unsafe extern "system" fn(UiaPtr) -> i32,
    pub get_FragmentRoot: unsafe extern "system" fn(UiaPtr, *mut UiaPtr) -> i32,
}

#[link(name = "uiautomationcore")]
extern "system" {
    pub fn UiaReturnRawElementProvider(
        hwnd: HWND,
        wp: WPARAM,
        lp: LPARAM,
        provider: UiaPtr,
    ) -> LRESULT;
}

#[link(name = "oleaut32")]
extern "system" {
    pub fn SysAllocStringLen(src: *const u16, len: u32) -> UiaPtr;
    pub fn SafeArrayCreateVector(vt: u16, lower: i32, count: u32) -> UiaPtr;
    pub fn SafeArrayPutElement(array: UiaPtr, index: *const i32, value: UiaPtr) -> i32;
    pub fn SafeArrayDestroy(array: UiaPtr) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn RoundRect(hdc: HDC, left: i32, top: i32, right: i32, bottom: i32, w: i32, h: i32)
        -> i32;
    pub fn CreateRoundRectRgn(
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        w: i32,
        h: i32,
    ) -> isize;
}

#[link(name = "user32")]
extern "system" {
    pub fn DrawIconEx(
        hdc: HDC,
        x: i32,
        y: i32,
        icon: isize,
        w: i32,
        h: i32,
        step: u32,
        background: isize,
        flags: u32,
    ) -> i32;
}

// Menu popup, shell menu and vector icons.
pub const WM_RBUTTONDOWN: u32 = 0x0204;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_DRAWITEM: u32 = 0x002B;
pub const WM_ACTIVATE: u32 = 0x0006;
pub const WM_SYSCOLORCHANGE: u32 = 0x0015;
pub const WM_SETTINGCHANGE: u32 = 0x001A;
pub const WM_CLOSE: u32 = 0x0010;
pub const WS_POPUP: u32 = 0x8000_0000;
pub const WS_DISABLED: u32 = 0x0800_0000;
pub const WS_CLIPCHILDREN: u32 = 0x0200_0000;
pub const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
pub const WS_EX_TOPMOST: u32 = 0x0000_0008;
pub const CS_DROPSHADOW: u32 = 0x0002_0000;
pub const BS_OWNERDRAW: u32 = 0x000B;
pub const ODS_SELECTED: u32 = 0x0001;
pub const ODS_FOCUS: u32 = 0x0010;
pub const VK_SPACE: usize = 0x20;
pub const VK_END: usize = 0x23;
pub const VK_HOME: usize = 0x24;
pub const VK_APPS: usize = 0x5D;
pub const VK_F10: usize = 0x79;

#[repr(C)]
pub struct DRAWITEMSTRUCT {
    pub CtlType: u32,
    pub CtlID: u32,
    pub itemID: u32,
    pub itemAction: u32,
    pub itemState: u32,
    pub hwndItem: HWND,
    pub hDC: HDC,
    pub rcItem: RECT,
    pub itemData: usize,
}

#[repr(C)]
#[derive(Default)]
pub struct MONITORINFO {
    pub cbSize: u32,
    pub rcMonitor: RECT,
    pub rcWork: RECT,
    pub dwFlags: u32,
}

#[repr(C)]
pub struct HighContrast {
    pub size: u32,
    pub flags: u32,
    pub scheme: *mut u16,
}

#[repr(C)]
pub struct ShellExecuteInfo {
    pub size: u32,
    pub mask: u32,
    pub hwnd: HWND,
    pub verb: *const u16,
    pub file: *const u16,
    pub parameters: *const u16,
    pub directory: *const u16,
    pub show: i32,
    pub instance: isize,
    pub id_list: *mut c_void,
    pub class: *const u16,
    pub class_key: isize,
    pub hot_key: u32,
    pub icon: isize,
    pub process: isize,
}

#[link(name = "user32")]
extern "system" {
    pub fn DestroyWindow(hwnd: HWND) -> i32;
    pub fn GetFocus() -> HWND;
    pub fn SetActiveWindow(hwnd: HWND) -> HWND;
    pub fn ClientToScreen(hwnd: HWND, pt: *mut POINT) -> i32;
    pub fn MonitorFromPoint(pt: POINT, flags: u32) -> isize;
    pub fn GetMonitorInfoW(monitor: isize, info: *mut MONITORINFO) -> i32;
    pub fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, ini: u32) -> i32;
    pub fn GetSysColor(index: i32) -> u32;
    pub fn OpenClipboard(owner: HWND) -> i32;
    pub fn EmptyClipboard() -> i32;
    pub fn SetClipboardData(format: u32, handle: isize) -> isize;
    pub fn CloseClipboard() -> i32;
    pub fn GetMenuItemCount(menu: HMENU) -> i32;
}

#[link(name = "msimg32")]
extern "system" {
    pub fn AlphaBlend(
        dst: HDC,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        src: HDC,
        sx: i32,
        sy: i32,
        sw: i32,
        sh: i32,
        blend: u32,
    ) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    pub fn DwmSetWindowAttribute(hwnd: HWND, attr: u32, value: *const c_void, size: u32) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    pub fn SHParseDisplayName(
        name: *const u16,
        bind: *mut c_void,
        pidl: *mut *mut c_void,
        sfgao: u32,
        out: *mut u32,
    ) -> i32;
    pub fn SHBindToParent(
        pidl: *mut c_void,
        iid: *const [u8; 16],
        folder: *mut *mut c_void,
        child: *mut *mut c_void,
    ) -> i32;
    pub fn SHBindToObject(
        folder: *mut c_void,
        pidl: *mut c_void,
        bind: *mut c_void,
        iid: *const [u8; 16],
        out: *mut *mut c_void,
    ) -> i32;
    pub fn SHOpenFolderAndSelectItems(
        folder: *mut c_void,
        count: u32,
        items: *const *mut c_void,
        flags: u32,
    ) -> i32;
    pub fn SHOpenWithDialog(owner: HWND, info: *const c_void) -> i32;
    pub fn ShellExecuteExW(info: *mut ShellExecuteInfo) -> i32;
}

#[link(name = "ole32")]
extern "system" {
    pub fn CoTaskMemFree(p: *mut c_void);
    pub fn CoCreateInstance(
        clsid: *const [u8; 16],
        outer: *mut c_void,
        context: u32,
        iid: *const [u8; 16],
        out: *mut *mut c_void,
    ) -> i32;
}
