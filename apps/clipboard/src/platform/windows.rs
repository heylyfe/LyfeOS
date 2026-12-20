use std::ffi::c_void;
use std::ptr::null_mut;
use std::thread;
use std::time::Duration;
use zeroize::Zeroizing;

use super::{ClipboardBackend, ClipboardError, ClipboardSnapshot};

const CF_UNICODETEXT: u32 = 13;
const GMEM_MOVEABLE: u32 = 0x0002;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const MAX_CLIPBOARD_BYTES: usize = 16 * 1024 * 1024;
const OPEN_ATTEMPTS: usize = 5;

#[link(name = "user32")]
extern "system" {
    fn OpenClipboard(owner: *mut c_void) -> i32;
    fn CloseClipboard() -> i32;
    fn GetClipboardData(format: u32) -> *mut c_void;
    fn SetClipboardData(format: u32, memory: *mut c_void) -> *mut c_void;
    fn EmptyClipboard() -> i32;
    fn GetClipboardOwner() -> *mut c_void;
    fn GetWindowThreadProcessId(window: *mut c_void, process_id: *mut u32) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
    fn GlobalLock(memory: *mut c_void) -> *mut c_void;
    fn GlobalUnlock(memory: *mut c_void) -> i32;
    fn GlobalFree(memory: *mut c_void) -> *mut c_void;
    fn GlobalSize(memory: *mut c_void) -> usize;
    fn OpenProcess(access: u32, inherit: i32, process_id: u32) -> *mut c_void;
    fn QueryFullProcessImageNameW(
        process: *mut c_void,
        flags: u32,
        image_name: *mut u16,
        size: *mut u32,
    ) -> i32;
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn GetLastError() -> u32;
}

#[derive(Debug, Default)]
pub struct WindowsClipboard;

impl ClipboardBackend for WindowsClipboard {
    fn read_text(&mut self) -> Result<Option<ClipboardSnapshot>, ClipboardError> {
        let _clipboard = open_clipboard()?;
        let memory = unsafe { GetClipboardData(CF_UNICODETEXT) };
        if memory.is_null() {
            return Ok(None);
        }
        let size = unsafe { GlobalSize(memory) };
        if size < 2 || size % 2 != 0 {
            return Err(ClipboardError::InvalidData(
                "invalid UTF-16 allocation size",
            ));
        }
        if size > MAX_CLIPBOARD_BYTES {
            return Err(ClipboardError::InvalidData("clipboard text exceeds 16 MiB"));
        }
        let pointer = unsafe { GlobalLock(memory) };
        if pointer.is_null() {
            return Err(last_error("lock"));
        }
        let _lock = GlobalLockGuard(memory);
        let units = unsafe { std::slice::from_raw_parts(pointer.cast::<u16>(), size / 2) };
        let length = units
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(units.len());
        let text = String::from_utf16(&units[..length])
            .map_err(|_| ClipboardError::InvalidData("clipboard text is not valid UTF-16"))?;
        drop(_lock);
        let source_app = unsafe { clipboard_owner_path() };
        Ok(Some(ClipboardSnapshot { text, source_app }))
    }

    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        if text.contains('\0') {
            return Err(ClipboardError::InvalidData(
                "clipboard text contains a null character",
            ));
        }
        let wide = Zeroizing::new(
            text.encode_utf16()
                .chain(std::iter::once(0))
                .collect::<Vec<u16>>(),
        );
        let byte_length = wide
            .len()
            .checked_mul(std::mem::size_of::<u16>())
            .ok_or(ClipboardError::InvalidData("clipboard text is too large"))?;
        let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, byte_length) };
        if memory.is_null() {
            return Err(last_error("allocate"));
        }
        let mut allocation = GlobalAllocation {
            memory,
            armed: true,
        };
        {
            let pointer = unsafe { GlobalLock(memory) };
            if pointer.is_null() {
                return Err(last_error("lock"));
            }
            let _lock = GlobalLockGuard(memory);
            unsafe {
                std::ptr::copy_nonoverlapping(
                    wide.as_ptr().cast::<u8>(),
                    pointer.cast::<u8>(),
                    byte_length,
                );
            }
        }
        let _clipboard = open_clipboard()?;
        if unsafe { EmptyClipboard() } == 0 {
            return Err(last_error("empty"));
        }
        if unsafe { SetClipboardData(CF_UNICODETEXT, memory) }.is_null() {
            return Err(last_error("set"));
        }
        allocation.armed = false;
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

struct GlobalLockGuard(*mut c_void);

impl Drop for GlobalLockGuard {
    fn drop(&mut self) {
        unsafe {
            GlobalUnlock(self.0);
        }
    }
}

struct GlobalAllocation {
    memory: *mut c_void,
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

struct ProcessHandle(*mut c_void);

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

fn open_clipboard() -> Result<ClipboardOpen, ClipboardError> {
    let mut code = 0;
    for attempt in 0..OPEN_ATTEMPTS {
        if unsafe { OpenClipboard(null_mut()) } != 0 {
            return Ok(ClipboardOpen);
        }
        code = unsafe { GetLastError() };
        if attempt + 1 < OPEN_ATTEMPTS {
            thread::sleep(Duration::from_millis(50));
        }
    }
    Err(ClipboardError::Os {
        operation: "open",
        code,
    })
}

fn last_error(operation: &'static str) -> ClipboardError {
    ClipboardError::Os {
        operation,
        code: unsafe { GetLastError() },
    }
}

unsafe fn clipboard_owner_path() -> Option<String> {
    let window = unsafe { GetClipboardOwner() };
    if window.is_null() {
        return None;
    }
    let mut process_id = 0_u32;
    if unsafe { GetWindowThreadProcessId(window, &mut process_id) } == 0 || process_id == 0 {
        return None;
    }
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id) };
    if process.is_null() {
        return None;
    }
    let _process = ProcessHandle(process);
    let mut buffer = [0_u16; 32_768];
    let mut length = buffer.len() as u32;
    if unsafe { QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut length) } == 0 {
        return None;
    }
    String::from_utf16(&buffer[..length as usize]).ok()
}
