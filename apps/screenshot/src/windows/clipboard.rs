use crate::{decode_dib, ClipboardBackend, ClipboardError, ClipboardPayload, MAX_FRAME_BYTES};
use std::cell::RefCell;
use std::ptr::null_mut;
use std::rc::Rc;
use windows_sys::Win32::Foundation::{GetLastError, GlobalFree, HANDLE, HGLOBAL, HWND};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardOwner, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};

const CF_DIB: u32 = 8;
const CF_DIBV5: u32 = 17;
const CF_UNICODETEXT: u32 = 13;
const MAX_CLIPBOARD_BYTES: usize = MAX_FRAME_BYTES + 64 * 1024;

struct State {
    hwnd: HWND,
    png_format: u32,
    png_pending: bool,
}

#[derive(Clone)]
pub struct WindowsClipboard {
    state: Rc<RefCell<State>>,
}

impl WindowsClipboard {
    pub fn new(hwnd: HWND) -> Result<Self, ClipboardError> {
        let png_format = register_png_format()?;
        Ok(Self {
            state: Rc::new(RefCell::new(State {
                hwnd,
                png_format,
                png_pending: false,
            })),
        })
    }

    pub fn render_format(&self, format: u32) -> bool {
        self.render_one(format)
    }

    pub fn render_all_formats(&self) -> bool {
        let hwnd = self.state.borrow().hwnd;
        let Ok(_clipboard) = (unsafe { open_clipboard(hwnd) }) else {
            return false;
        };
        if unsafe { GetClipboardOwner() } != hwnd {
            return false;
        }
        let format = self.state.borrow().png_format;
        self.render_one(format)
    }

    pub fn clear_if_owner_changed(&self) {
        let state = self.state.borrow();
        if unsafe { GetClipboardOwner() } != state.hwnd {
            drop(state);
            self.clear();
        }
    }

    pub fn clear(&self) {
        self.state.borrow_mut().png_pending = false;
    }

    fn render_one(&self, format: u32) -> bool {
        {
            let state = self.state.borrow();
            if format == 0 || format != state.png_format || !state.png_pending {
                return false;
            }
        }
        let png = match clipboard_png() {
            Ok(png) => png,
            Err(error) => {
                eprintln!("Screenshot delayed PNG: {error}");
                return false;
            }
        };
        if unsafe { set_global_bytes(format, &png) }.is_err() {
            return false;
        }
        self.state.borrow_mut().png_pending = false;
        true
    }
}

impl ClipboardBackend for WindowsClipboard {
    fn write(&mut self, payload: &ClipboardPayload, defer_png: bool) -> Result<(), ClipboardError> {
        self.clear();
        let hwnd = self.state.borrow().hwnd;
        let _clipboard = unsafe { open_clipboard(hwnd) }?;
        if unsafe { EmptyClipboard() } == 0 {
            return Err(os_error("EmptyClipboard"));
        }
        unsafe {
            set_global_bytes(CF_DIB, payload.dib())?;
            set_global_bytes(CF_DIBV5, payload.dibv5())?;
        }
        let png_format = register_png_format()?;
        if defer_png {
            unsafe {
                SetClipboardData(png_format, null_mut());
            }
        } else {
            let png = payload.render_png()?;
            unsafe { set_global_bytes(png_format, &png) }?;
        }
        let mut state = self.state.borrow_mut();
        state.png_format = png_format;
        state.png_pending = defer_png;
        Ok(())
    }

    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        self.clear();
        let hwnd = self.state.borrow().hwnd;
        let _clipboard = unsafe { open_clipboard(hwnd) }?;
        if unsafe { EmptyClipboard() } == 0 {
            return Err(os_error("EmptyClipboard"));
        }
        let bytes = text
            .encode_utf16()
            .chain(Some(0))
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        unsafe {
            set_global_bytes(CF_UNICODETEXT, &bytes)?;
        }
        Ok(())
    }
}

struct ClipboardOpen;

impl Drop for ClipboardOpen {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}

struct GlobalAllocation {
    memory: HGLOBAL,
    armed: bool,
}

impl Drop for GlobalAllocation {
    fn drop(&mut self) {
        if self.armed {
            unsafe {
                GlobalFree(self.memory);
            }
        }
    }
}

struct GlobalLockGuard(HGLOBAL);

impl Drop for GlobalLockGuard {
    fn drop(&mut self) {
        unsafe {
            GlobalUnlock(self.0);
        }
    }
}

unsafe fn open_clipboard(hwnd: HWND) -> Result<ClipboardOpen, ClipboardError> {
    if unsafe { OpenClipboard(hwnd) } == 0 {
        Err(ClipboardError::Locked)
    } else {
        Ok(ClipboardOpen)
    }
}

unsafe fn set_global_bytes(format: u32, bytes: &[u8]) -> Result<(), ClipboardError> {
    let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) };
    if memory.is_null() {
        return Err(os_error("GlobalAlloc"));
    }
    let mut allocation = GlobalAllocation {
        memory,
        armed: true,
    };
    let pointer = unsafe { GlobalLock(memory) };
    if pointer.is_null() {
        return Err(os_error("GlobalLock"));
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer.cast::<u8>(), bytes.len());
        GlobalUnlock(memory);
    }
    if unsafe { SetClipboardData(format, memory as HANDLE) }.is_null() {
        return Err(os_error("SetClipboardData"));
    }
    allocation.armed = false;
    Ok(())
}

fn clipboard_png() -> Result<Vec<u8>, ClipboardError> {
    let bytes = match unsafe { read_clipboard_bytes(CF_DIBV5) }? {
        Some(bytes) => bytes,
        None => unsafe { read_clipboard_bytes(CF_DIB) }?.ok_or_else(|| {
            ClipboardError::InvalidPayload("the clipboard DIB is no longer available".to_owned())
        })?,
    };
    let frame = decode_dib(&bytes)?;
    Ok(frame.encode_png()?)
}

unsafe fn read_clipboard_bytes(format: u32) -> Result<Option<Vec<u8>>, ClipboardError> {
    let memory = unsafe { GetClipboardData(format) };
    if memory.is_null() {
        return Ok(None);
    }
    let size = unsafe { GlobalSize(memory) };
    if size == 0 || size > MAX_CLIPBOARD_BYTES {
        return Err(ClipboardError::InvalidPayload(
            "clipboard DIB has an invalid or excessive size".to_owned(),
        ));
    }
    let pointer = unsafe { GlobalLock(memory) };
    if pointer.is_null() {
        return Err(os_error("GlobalLock"));
    }
    let _lock = GlobalLockGuard(memory);
    let bytes = unsafe { std::slice::from_raw_parts(pointer.cast::<u8>(), size) };
    Ok(Some(bytes.to_vec()))
}

fn register_png_format() -> Result<u32, ClipboardError> {
    let name = "PNG".encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let format = unsafe { RegisterClipboardFormatW(name.as_ptr()) };
    if format == 0 {
        Err(os_error("RegisterClipboardFormatW"))
    } else {
        Ok(format)
    }
}

fn os_error(operation: &str) -> ClipboardError {
    ClipboardError::Os(format!("{operation} failed with OS error {}", unsafe {
        GetLastError()
    }))
}
